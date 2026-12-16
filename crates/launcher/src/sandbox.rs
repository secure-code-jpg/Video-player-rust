//! Access to the Flatpak Spawn portal over the sandbox's filtered session bus.

use std::{
    collections::HashMap,
    fmt,
    fs::File,
    future::{Future, poll_fn},
    io,
    os::{
        fd::{AsFd, OwnedFd},
        unix::process::ExitStatusExt,
    },
    path::Path,
    pin::{Pin, pin},
    process::ExitStatus,
    task::Poll,
    time::Duration,
};

use launcher::chooser::{Chooser, SelectionKind, open_video};
use protocol::{Incoming, Message, SelectionError, Sender};
use zbus::{
    Address, Connection, Fd, Variant,
    address::Transport,
    connection::Builder,
    export::futures_core::Stream,
    proxy::{CacheProperties, SignalStream},
};
use zruntime::{AsyncIo, Shared, SharedRuntime};

const MINIMUM_PORTAL_VERSION: u32 = 4;
const PORTAL_METHOD_TIMEOUT: Duration = Duration::from_secs(5);
const STARTUP_TIMEOUT: Duration = Duration::from_secs(10);
const CONTROL_SEND_TIMEOUT: Duration = Duration::from_secs(2);
const TERMINATION_GRACE: Duration = Duration::from_secs(2);
const MAX_DISCARDED_REQUESTS: usize = 16;

const CLEAR_ENV: u32 = 1;
const SANDBOX: u32 = 4;
const NO_NETWORK: u32 = 8;
const WATCH_BUS: u32 = 16;
const SHARE_DISPLAY: u32 = 1;
const SHARE_SOUND: u32 = 2;
const SHARE_GPU: u32 = 4;
const SIGKILL: u32 = 9;

#[zbus::proxy(
    interface = "org.freedesktop.portal.Flatpak",
    default_service = "org.freedesktop.portal.Flatpak",
    default_path = "/org/freedesktop/portal/Flatpak"
)]
trait Flatpak {
    #[zbus(property, name = "version")]
    fn version(&self) -> zbus::Result<u32>;

    fn spawn(
        &self,
        cwd_path: &[u8],
        argv: &[&[u8]],
        fds: &HashMap<u32, Fd<'_>>,
        envs: &HashMap<&str, &str>,
        flags: u32,
        options: &HashMap<&str, Variant<'_>>,
    ) -> zbus::Result<u32>;

    fn spawn_signal(&self, pid: u32, signal: u32, to_process_group: bool) -> zbus::Result<()>;
}

#[derive(Debug)]
pub(crate) enum Error {
    OutsideFlatpak,
    InvalidSessionBus,
    InvalidWaylandDisplay,
    UnsupportedPortal(u32),
    Portal(zbus::Error),
    Runtime(std::io::Error),
    ControlSocket(std::io::Error),
    StartupTimedOut,
    ShutdownTimedOut,
    MissingReady,
    PortalDisconnected,
    PlayerExited(ExitStatus),
    WorkerFailed(String),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutsideFlatpak => formatter.write_str("Run the launcher through Flatpak."),
            Self::InvalidSessionBus => formatter.write_str("The Unix session bus is unavailable."),
            Self::InvalidWaylandDisplay => {
                formatter.write_str("The Wayland display is unavailable.")
            }
            Self::UnsupportedPortal(version) => {
                write!(
                    formatter,
                    "Flatpak Spawn portal version {version} is too old."
                )
            }
            Self::Portal(error) => write!(formatter, "Flatpak Spawn portal error: {error}"),
            Self::Runtime(error) => write!(formatter, "Launcher runtime error: {error}"),
            Self::ControlSocket(error) => write!(formatter, "Control socket error: {error}"),
            Self::MissingReady => formatter.write_str("The sandboxed player did not send Ready."),
            Self::StartupTimedOut => {
                formatter.write_str("The sandboxed player did not start in time.")
            }
            Self::ShutdownTimedOut => {
                formatter.write_str("The sandboxed player did not exit in time.")
            }
            Self::PortalDisconnected => {
                formatter.write_str("The Flatpak Spawn portal disconnected.")
            }
            Self::PlayerExited(status) => {
                if let Some(code) = status.code() {
                    write!(formatter, "The sandboxed player exited with code {code}.")
                } else {
                    write!(formatter, "The sandboxed player failed with {status}.")
                }
            }
            Self::WorkerFailed(message) => {
                write!(
                    formatter,
                    "The sandboxed player failed: {}",
                    message.escape_debug()
                )
            }
        }
    }
}

impl std::error::Error for Error {}

impl From<zbus::Error> for Error {
    fn from(error: zbus::Error) -> Self {
        Self::Portal(error)
    }
}

async fn connect() -> Result<Connection, Error> {
    if !Path::new("/.flatpak-info").is_file() {
        return Err(Error::OutsideFlatpak);
    }

    let address = std::env::var("DBUS_SESSION_BUS_ADDRESS")
        .map_err(|_| Error::InvalidSessionBus)?
        .parse::<Address>()
        .map_err(|_| Error::InvalidSessionBus)?;
    if !matches!(address.transport(), Transport::Unix(_)) {
        return Err(Error::InvalidSessionBus);
    }

    Ok(Builder::address(address)
        .method_timeout(PORTAL_METHOD_TIMEOUT)
        .build()
        .await?)
}

pub(crate) async fn run(video: Option<&Path>) -> Result<(), Error> {
    let runtime = SharedRuntime::current().map_err(Error::Runtime)?;
    let connection = connect().await?;
    let portal = FlatpakProxy::builder(&connection)
        .cache_properties(CacheProperties::No)
        .build()
        .await?;
    let version = portal.version().await?;
    if version < MINIMUM_PORTAL_VERSION {
        return Err(Error::UnsupportedPortal(version));
    }
    // Subscribe before spawning so a fast exit cannot race signal registration.
    let mut signals = portal.inner().receive_signal("SpawnExited").await?;
    let (control, worker_control) =
        protocol::control_socket_pair().map_err(Error::ControlSocket)?;
    let pid = {
        let descriptors = spawn_descriptors(&worker_control);
        spawn_player(&portal, &descriptors).await?
    };
    drop(worker_control);

    match supervise_worker(&mut signals, pid, control, &connection, &runtime, video).await {
        Ok(WorkerOutcome::Exited(status)) => status,
        Ok(WorkerOutcome::Closing) => {
            exit_result(stop_player(&portal, &mut signals, pid, &runtime).await?)
        }
        Err(error) => {
            let _ = stop_player(&portal, &mut signals, pid, &runtime).await;
            Err(error)
        }
    }
}

fn spawn_descriptors<'fd>(control: &'fd OwnedFd) -> HashMap<u32, Fd<'fd>> {
    HashMap::from([(protocol::CONTROL_FD, Fd::Borrowed(control.as_fd()))])
}

enum WorkerOutcome {
    Exited(Result<(), Error>),
    Closing,
}

enum WorkerStartup {
    Received(Option<Incoming>),
    Exited(u32),
}

async fn supervise_worker(
    signals: &mut SignalStream<'_>,
    pid: u32,
    control: OwnedFd,
    connection: &Connection,
    runtime: &SharedRuntime,
    video: Option<&Path>,
) -> Result<WorkerOutcome, Error> {
    let control = AsyncIo::new(runtime, File::from(control)).map_err(Error::ControlSocket)?;
    let mut exit = pin!(wait_for_exit(signals, pid));
    let startup = runtime
        .timeout(STARTUP_TIMEOUT, async {
            let mut ready =
                pin!(control.read_with(|socket| protocol::receive_control(socket, Sender::Worker)));
            poll_fn(|context| {
                if let Poll::Ready(incoming) = ready.as_mut().poll(context) {
                    return Poll::Ready(
                        incoming
                            .map(WorkerStartup::Received)
                            .map_err(Error::ControlSocket),
                    );
                }
                exit.as_mut()
                    .poll(context)
                    .map(|status| status.map(WorkerStartup::Exited))
            })
            .await
        })
        .await
        .map_err(|_| Error::StartupTimedOut)??;
    let incoming = match startup {
        WorkerStartup::Received(incoming) => incoming,
        WorkerStartup::Exited(status) => {
            return Ok(WorkerOutcome::Exited(
                exit_result(status).and(Err(Error::MissingReady)),
            ));
        }
    };
    match confirm_worker_ready(incoming) {
        Ok(()) => {}
        Err(Error::MissingReady) => {
            // The socket can close before the portal delivers SpawnExited.
            match runtime.timeout(TERMINATION_GRACE, exit.as_mut()).await {
                Ok(status) => {
                    return Ok(WorkerOutcome::Exited(
                        exit_result(status?).and(Err(Error::MissingReady)),
                    ));
                }
                Err(_) => return Err(Error::MissingReady),
            }
        }
        Err(error) => return Err(error),
    }
    if let Some(path) = video {
        send_selection(
            &control,
            runtime,
            SelectionKind::Video,
            open_video(path).map(Some),
        )
        .await?;
    }
    let mut requests = pin!(serve_requests(&control, runtime, async |kind| {
        let mut chooser = Chooser::new(connection, runtime).await?;
        chooser.select(kind).await
    }));
    poll_fn(|context| {
        // Prefer a queued worker diagnostic over the exit signal it precedes.
        if let Poll::Ready(result) = requests.as_mut().poll(context) {
            return Poll::Ready(result);
        }
        if let Poll::Ready(status) = exit.as_mut().poll(context) {
            return Poll::Ready(status.map(|status| WorkerOutcome::Exited(exit_result(status))));
        }
        Poll::Pending
    })
    .await
}

async fn receive_request(control: &AsyncIo<File, Shared>) -> Result<Option<SelectionKind>, Error> {
    let incoming = control
        .read_with(|socket| protocol::receive_control(socket, Sender::Worker))
        .await
        .map_err(Error::ControlSocket)?;
    match incoming {
        Some(Incoming::Control(Message::RequestOpenVideo)) => Ok(Some(SelectionKind::Video)),
        Some(Incoming::Control(Message::RequestOpenAudio)) => Ok(Some(SelectionKind::Audio)),
        Some(Incoming::Control(Message::RequestOpenSubtitle)) => Ok(Some(SelectionKind::Subtitle)),
        Some(Incoming::Control(Message::WorkerError(message))) => Err(Error::WorkerFailed(message)),
        Some(Incoming::Control(Message::Closing)) | None => Ok(None),
        _ => Err(Error::ControlSocket(io::Error::new(
            io::ErrorKind::InvalidData,
            "Unexpected message after player startup.",
        ))),
    }
}

async fn serve_requests(
    control: &AsyncIo<File, Shared>,
    runtime: &SharedRuntime,
    mut select: impl AsyncFnMut(SelectionKind) -> Result<Option<OwnedFd>, SelectionError>,
) -> Result<WorkerOutcome, Error> {
    while let Some(kind) = receive_request(control).await? {
        let mut selection = pin!(select(kind));
        let closed = async {
            // Tolerate a small burst while a chooser is already pending, but
            // prevent a worker from endlessly keeping the launcher ready to read.
            for _ in 0..=MAX_DISCARDED_REQUESTS {
                if receive_request(control).await?.is_none() {
                    return Ok(());
                }
            }
            Err(Error::ControlSocket(io::Error::new(
                io::ErrorKind::InvalidData,
                "Too many concurrent file selection requests.",
            )))
        };
        let mut closed = pin!(closed);
        let picked = poll_fn(|context| {
            if let Poll::Ready(result) = closed.as_mut().poll(context) {
                return Poll::Ready(result.map(|()| None));
            }
            selection
                .as_mut()
                .poll(context)
                .map(|result| Ok(Some(result)))
        })
        .await?;
        let Some(picked) = picked else {
            return Ok(WorkerOutcome::Closing);
        };
        send_selection(control, runtime, kind, picked).await?;
    }
    Ok(WorkerOutcome::Closing)
}

async fn send_selection(
    control: &AsyncIo<File, Shared>,
    runtime: &SharedRuntime,
    kind: SelectionKind,
    picked: Result<Option<OwnedFd>, SelectionError>,
) -> Result<(), Error> {
    let (reply, descriptor) = match picked {
        Ok(Some(descriptor)) => match kind {
            SelectionKind::Video => (Message::VideoDescriptor, Some(descriptor)),
            SelectionKind::Subtitle => (Message::SubtitleDescriptor, Some(descriptor)),
            SelectionKind::Audio => (Message::AudioDescriptor, Some(descriptor)),
        },
        Ok(None) => (Message::SelectionCancelled, None),
        Err(error) => (Message::SelectionFailed(error), None),
    };
    runtime
        .timeout(
            CONTROL_SEND_TIMEOUT,
            control.write_with(|socket| {
                protocol::send_control(socket, reply.clone(), descriptor.as_ref().map(AsFd::as_fd))
            }),
        )
        .await
        .map_err(|_| Error::ControlSocket(io::ErrorKind::TimedOut.into()))?
        .map_err(Error::ControlSocket)
}

fn confirm_worker_ready(incoming: Option<Incoming>) -> Result<(), Error> {
    match incoming {
        Some(Incoming::Control(Message::Ready)) => Ok(()),
        Some(Incoming::Control(Message::WorkerError(message))) => Err(Error::WorkerFailed(message)),
        None => Err(Error::MissingReady),
        _ => Err(Error::ControlSocket(io::Error::new(
            io::ErrorKind::InvalidData,
            "Unexpected message during player startup.",
        ))),
    }
}

async fn spawn_player(portal: &FlatpakProxy<'_>, fds: &HashMap<u32, Fd<'_>>) -> Result<u32, Error> {
    let display = std::env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "wayland-0".to_owned());
    if !display.starts_with("wayland-") || display.contains('/') {
        return Err(Error::InvalidWaylandDisplay);
    }
    let environment = HashMap::from([("LANG", "C.UTF-8"), ("WAYLAND_DISPLAY", display.as_str())]);
    let argv = [c"/app/bin/player".to_bytes_with_nul()];
    let options = HashMap::from([(
        "sandbox-flags",
        Variant::from(SHARE_DISPLAY | SHARE_SOUND | SHARE_GPU),
    )]);
    portal
        .spawn(
            c"/".to_bytes_with_nul(),
            &argv,
            fds,
            &environment,
            CLEAR_ENV | SANDBOX | NO_NETWORK | WATCH_BUS,
            &options,
        )
        .await
        .map_err(Error::from)
}

async fn wait_for_exit(signals: &mut SignalStream<'_>, pid: u32) -> Result<u32, Error> {
    loop {
        let signal = poll_fn(|context| Pin::new(&mut *signals).poll_next(context))
            .await
            .ok_or(Error::PortalDisconnected)?;
        let (signal_pid, status) = signal.body().deserialize::<(u32, u32)>()?;
        if signal_pid == pid {
            return Ok(status);
        }
    }
}

fn exit_result(status: u32) -> Result<(), Error> {
    if status == 0 {
        Ok(())
    } else {
        Err(Error::PlayerExited(ExitStatus::from_raw(status as i32)))
    }
}

async fn stop_player(
    portal: &FlatpakProxy<'_>,
    signals: &mut SignalStream<'_>,
    pid: u32,
    runtime: &SharedRuntime,
) -> Result<u32, Error> {
    match runtime
        .timeout(TERMINATION_GRACE, wait_for_exit(signals, pid))
        .await
    {
        Ok(status) => status,
        Err(_) => {
            let signal = portal.spawn_signal(pid, SIGKILL, true).await;
            // A worker can exit after the deadline and before SpawnSignal.
            // Check the exit notification even if the portal no longer knows its PID.
            runtime
                .timeout(TERMINATION_GRACE, wait_for_exit(signals, pid))
                .await
                .map_err(|_| signal.err().map_or(Error::ShutdownTimedOut, Error::from))?
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn reports_worker_exit_codes_and_signal_names() {
        assert!(exit_result(0).is_ok());
        assert_eq!(
            exit_result(1 << 8).unwrap_err().to_string(),
            "The sandboxed player exited with code 1."
        );
        assert_eq!(
            exit_result(SIGKILL).unwrap_err().to_string(),
            "The sandboxed player failed with signal: 9 (SIGKILL)."
        );
    }

    struct TestSpawn;

    #[zbus::interface(name = "org.freedesktop.portal.Flatpak")]
    impl TestSpawn {
        fn spawn(
            &self,
            cwd_path: &[u8],
            argv: Vec<Vec<u8>>,
            fds: HashMap<u32, Fd<'_>>,
            envs: HashMap<&str, &str>,
            flags: u32,
            options: HashMap<&str, Variant<'_>>,
        ) -> zbus::fdo::Result<u32> {
            assert_eq!(cwd_path, c"/".to_bytes_with_nul());
            assert_eq!(argv, [c"/app/bin/player".to_bytes_with_nul()]);
            assert_eq!(fds.len(), 1);
            assert_eq!(envs.len(), 2);
            assert_eq!(envs["LANG"], "C.UTF-8");
            assert!(envs["WAYLAND_DISPLAY"].starts_with("wayland-"));
            assert_eq!(flags, CLEAR_ENV | SANDBOX | NO_NETWORK | WATCH_BUS);
            assert_eq!(
                options["sandbox-flags"].downcast_ref::<u32>()?,
                SHARE_DISPLAY | SHARE_SOUND | SHARE_GPU,
            );
            protocol::validate_control_socket(&fds[&protocol::CONTROL_FD])
                .map_err(|error| zbus::fdo::Error::Failed(error.to_string()))?;
            Ok(42)
        }

        async fn spawn_signal(
            &self,
            pid: u32,
            signal: u32,
            to_process_group: bool,
            #[zbus(signal_emitter)] emitter: zbus::object_server::SignalEmitter<'_>,
        ) -> zbus::fdo::Result<()> {
            assert_eq!(pid, 42);
            assert_eq!(signal, SIGKILL);
            assert!(to_process_group);
            Self::spawn_exited(&emitter, pid, 0).await?;
            Err(zbus::fdo::Error::UnixProcessIdUnknown("No such pid".into()))
        }

        #[zbus(signal)]
        async fn spawn_exited(
            emitter: &zbus::object_server::SignalEmitter<'_>,
            pid: u32,
            exit_status: u32,
        ) -> zbus::Result<()>;
    }

    #[test]
    #[ignore = "run inside a private dbus-run-session"]
    fn spawn_uses_private_socket_and_reaps_worker_after_signal_race() {
        zbus::block_on(async {
            let runtime = SharedRuntime::current().unwrap();
            let _portal = Builder::session()
                .name("org.freedesktop.portal.Flatpak")
                .serve_at("/org/freedesktop/portal/Flatpak", TestSpawn)
                .build()
                .await
                .unwrap();
            let connection = Builder::session()
                .method_timeout(Duration::from_secs(2))
                .build()
                .await
                .unwrap();
            let portal = FlatpakProxy::new(&connection).await.unwrap();
            let mut signals = portal.inner().receive_signal("SpawnExited").await.unwrap();
            let (control, worker) = protocol::control_socket_pair().unwrap();
            let fds = spawn_descriptors(&worker);
            let pid = spawn_player(&portal, &fds).await.unwrap();
            assert_eq!(pid, 42);
            protocol::send_control(&worker, Message::Ready, None).unwrap();
            protocol::send_control(&worker, Message::Closing, None).unwrap();
            let video = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
            let outcome = runtime
                .timeout(
                    Duration::from_secs(2),
                    supervise_worker(
                        &mut signals,
                        pid,
                        control,
                        &connection,
                        &runtime,
                        Some(&video),
                    ),
                )
                .await
                .unwrap()
                .unwrap();
            assert!(matches!(outcome, WorkerOutcome::Closing));
            // No chooser request was sent. Startup delivers the forwarded file once.
            let Some(Incoming::Video(fd)) =
                protocol::receive_control(&worker, Sender::Launcher).unwrap()
            else {
                panic!("Expected the startup video");
            };
            use std::io::Read;
            let mut contents = String::new();
            File::from(fd).read_to_string(&mut contents).unwrap();
            assert_eq!(contents, include_str!("../Cargo.toml"));
            assert!(
                protocol::receive_control(&worker, Sender::Launcher)
                    .unwrap()
                    .is_none()
            );
            assert_eq!(
                stop_player(&portal, &mut signals, pid, &runtime)
                    .await
                    .unwrap(),
                0
            );
        });
    }

    #[test]
    fn one_chooser_handles_a_burst_and_cancellation_keeps_worker_connected() {
        zbus::block_on(async {
            let runtime = SharedRuntime::current().unwrap();
            let (launcher, worker) = protocol::control_socket_pair().unwrap();
            let launcher = AsyncIo::new(&runtime, File::from(launcher)).unwrap();
            let worker = AsyncIo::new(&runtime, File::from(worker)).unwrap();
            for message in [
                Message::RequestOpenVideo,
                Message::RequestOpenVideo,
                Message::RequestOpenSubtitle,
            ] {
                protocol::send_control(worker.get_ref(), message, None).unwrap();
            }

            let selections = Cell::new(0);
            let mut requests = pin!(serve_requests(&launcher, &runtime, async |kind| {
                selections.set(selections.get() + 1);
                match kind {
                    SelectionKind::Video => Ok(None),
                    SelectionKind::Subtitle | SelectionKind::Audio => {
                        Err(SelectionError::FileUnavailable)
                    }
                }
            }));
            let mut worker = pin!(async {
                let read = async {
                    worker
                        .read_with(|socket| protocol::receive_control(socket, Sender::Launcher))
                        .await
                        .unwrap()
                };
                assert!(matches!(
                    read.await,
                    Some(Incoming::Control(Message::SelectionCancelled))
                ));
                assert_eq!(selections.get(), 1);
                protocol::send_control(worker.get_ref(), Message::RequestOpenSubtitle, None)
                    .unwrap();
                let reply = worker
                    .read_with(|socket| protocol::receive_control(socket, Sender::Launcher))
                    .await
                    .unwrap();
                assert!(matches!(
                    reply,
                    Some(Incoming::Control(Message::SelectionFailed(
                        SelectionError::FileUnavailable
                    )))
                ));
                assert_eq!(selections.get(), 2);
                protocol::send_control(worker.get_ref(), Message::Closing, None).unwrap();
            });
            let mut worker_finished = false;
            let outcome = runtime
                .timeout(
                    Duration::from_secs(2),
                    poll_fn(|context| {
                        if !worker_finished {
                            worker_finished = worker.as_mut().poll(context).is_ready();
                        }
                        requests.as_mut().poll(context)
                    }),
                )
                .await
                .unwrap()
                .unwrap();
            assert!(matches!(outcome, WorkerOutcome::Closing));
        });
    }

    #[test]
    fn worker_startup_error_is_reported_to_the_launcher() {
        let (launcher, worker) = protocol::control_socket_pair().unwrap();
        protocol::send_control(
            &worker,
            Message::WorkerError("libmpv initialization failed".to_owned()),
            None,
        )
        .unwrap();
        let incoming = protocol::receive_control(&launcher, Sender::Worker).unwrap();
        assert!(matches!(
            confirm_worker_ready(incoming),
            Err(Error::WorkerFailed(message)) if message == "libmpv initialization failed"
        ));
    }

    #[test]
    fn limits_concurrent_selection_requests() {
        zbus::block_on(async {
            let runtime = SharedRuntime::current().unwrap();
            let (launcher, worker) = protocol::control_socket_pair().unwrap();
            let launcher = AsyncIo::new(&runtime, File::from(launcher)).unwrap();
            // The first request opens the chooser. The rest arrive while it is pending.
            for _ in 0..MAX_DISCARDED_REQUESTS + 2 {
                protocol::send_control(&worker, Message::RequestOpenVideo, None).unwrap();
            }
            let result = runtime
                .timeout(
                    Duration::from_secs(2),
                    serve_requests(&launcher, &runtime, async |_| {
                        std::future::pending::<Result<Option<OwnedFd>, SelectionError>>().await
                    }),
                )
                .await
                .unwrap();
            assert!(matches!(
                result,
                Err(Error::ControlSocket(error)) if error.kind() == io::ErrorKind::InvalidData
            ));
        });
    }

    #[test]
    fn video_selection_is_sent_over_the_existing_control_socket() {
        zbus::block_on(async {
            let runtime = SharedRuntime::current().unwrap();
            let (launcher, worker) = protocol::control_socket_pair().unwrap();
            let launcher = AsyncIo::new(&runtime, File::from(launcher)).unwrap();
            let worker = AsyncIo::new(&runtime, File::from(worker)).unwrap();
            let source = File::open("/proc/self/status").unwrap();
            let selections = Cell::new(0);
            let mut requests = pin!(serve_requests(&launcher, &runtime, async |kind| {
                assert!(matches!(kind, SelectionKind::Video));
                selections.set(selections.get() + 1);
                Ok(Some(source.try_clone().unwrap().into()))
            }));
            let mut worker_task = pin!(async {
                protocol::send_control(worker.get_ref(), Message::RequestOpenVideo, None).unwrap();
                let incoming = worker
                    .read_with(|socket| protocol::receive_control(socket, Sender::Launcher))
                    .await
                    .unwrap();
                let Some(Incoming::Video(descriptor)) = incoming else {
                    panic!("Expected the selected video descriptor");
                };
                let mut contents = String::new();
                use std::io::Read;
                File::from(descriptor)
                    .read_to_string(&mut contents)
                    .unwrap();
                assert!(contents.starts_with("Name:"));
                assert_eq!(selections.get(), 1);
                protocol::send_control(worker.get_ref(), Message::Closing, None).unwrap();
            });
            let mut worker_finished = false;
            let outcome = runtime
                .timeout(
                    Duration::from_secs(2),
                    poll_fn(|context| {
                        if !worker_finished {
                            worker_finished = worker_task.as_mut().poll(context).is_ready();
                        }
                        requests.as_mut().poll(context)
                    }),
                )
                .await
                .unwrap()
                .unwrap();
            assert!(worker_finished);
            assert!(matches!(outcome, WorkerOutcome::Closing));
        });
    }
}
