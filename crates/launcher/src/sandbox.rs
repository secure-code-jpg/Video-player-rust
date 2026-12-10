//! Access to the Flatpak Spawn portal over the sandbox's filtered session bus.

use std::{
    collections::HashMap,
    fmt,
    fs::File,
    future::{Future, poll_fn},
    io,
    os::fd::{AsFd, OwnedFd},
    path::Path,
    pin::{Pin, pin},
    task::Poll,
    time::Duration,
};

use launcher::chooser::{Chooser, SelectionKind};
use protocol::{Incoming, Message, SelectionError, Sender};
use zbus::{
    Address, Connection, Fd, Variant, address::Transport, connection::Builder,
    export::futures_core::Stream, proxy::SignalStream,
};
use zruntime::{AsyncIo, Shared, SharedRuntime};

const MINIMUM_PORTAL_VERSION: u32 = 4;
const PORTAL_METHOD_TIMEOUT: Duration = Duration::from_secs(5);
const STARTUP_TIMEOUT: Duration = Duration::from_secs(10);
const CONTROL_SEND_TIMEOUT: Duration = Duration::from_secs(2);
const TERMINATION_GRACE: Duration = Duration::from_secs(2);

const CLEAR_ENV: u32 = 1;
const SANDBOX: u32 = 4;
const NO_NETWORK: u32 = 8;
const WATCH_BUS: u32 = 16;
const NOTIFY_START: u32 = 64;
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

    #[zbus(property, name = "supports")]
    fn supports(&self) -> zbus::Result<u32>;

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
    PlayerExited(u32),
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
                write!(
                    formatter,
                    "The sandboxed player failed with wait status {status}."
                )
            }
            Self::WorkerFailed(message) => {
                write!(formatter, "The sandboxed player failed: {message}")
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

pub(crate) async fn run() -> Result<(), Error> {
    let runtime = SharedRuntime::current().map_err(Error::Runtime)?;
    let connection = connect().await?;
    let portal = FlatpakProxy::new(&connection).await?;
    let version = portal.version().await?;
    if version < MINIMUM_PORTAL_VERSION {
        return Err(Error::UnsupportedPortal(version));
    }
    portal.supports().await?;

    // Subscribe before spawning so a fast exit cannot race signal registration.
    let mut signals = portal.inner().receive_all_signals().await?;
    let mut media = None;
    loop {
        let (control, worker_control) =
            protocol::control_socket_pair().map_err(Error::ControlSocket)?;
        let pid = {
            let descriptors = spawn_descriptors(&worker_control, media.as_ref());
            spawn_player(&portal, &descriptors).await?
        };
        drop(worker_control);
        drop(media.take());

        let result = supervise_worker(&mut signals, pid, control, &connection, &runtime).await;
        match result {
            Ok(WorkerOutcome::Exited(status)) => return status,
            Ok(WorkerOutcome::Replace(descriptor)) => {
                stop_player(&portal, &mut signals, pid, &runtime).await?;
                media = Some(descriptor);
            }
            Ok(WorkerOutcome::Closing) => {
                return exit_result(stop_player(&portal, &mut signals, pid, &runtime).await?);
            }
            Err(error) => {
                let _ = stop_player(&portal, &mut signals, pid, &runtime).await;
                return Err(error);
            }
        }
    }
}

fn spawn_descriptors<'fd>(
    control: &'fd OwnedFd,
    media: Option<&'fd OwnedFd>,
) -> HashMap<u32, Fd<'fd>> {
    let mut descriptors = HashMap::from([(protocol::CONTROL_FD, Fd::Borrowed(control.as_fd()))]);
    if let Some(media) = media {
        descriptors.insert(protocol::VIDEO_FD, Fd::Borrowed(media.as_fd()));
    }
    descriptors
}

enum WorkerOutcome {
    Exited(Result<(), Error>),
    Closing,
    Replace(OwnedFd),
}

async fn supervise_worker(
    signals: &mut SignalStream<'_>,
    pid: u32,
    control: OwnedFd,
    connection: &Connection,
    runtime: &SharedRuntime,
) -> Result<WorkerOutcome, Error> {
    let event = runtime
        .timeout(STARTUP_TIMEOUT, player_event(signals, pid))
        .await
        .map_err(|_| Error::StartupTimedOut)??;
    if let PlayerEvent::Exited(status) = event {
        let ready = confirm_worker_ready(&control);
        let status = match ready {
            Ok(()) => exit_result(status),
            Err(Error::WorkerFailed(message)) => Err(Error::WorkerFailed(message)),
            Err(Error::MissingReady) => match exit_result(status) {
                Err(error) => Err(error),
                Ok(()) => Err(Error::MissingReady),
            },
            Err(error) => Err(error),
        };
        return Ok(WorkerOutcome::Exited(status));
    }

    match confirm_worker_ready(&control) {
        Ok(()) => {}
        Err(Error::MissingReady) => {
            // The socket can close before the portal delivers SpawnExited.
            match runtime
                .timeout(TERMINATION_GRACE, wait_for_exit(signals, pid))
                .await
            {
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
    let control = AsyncIo::new(runtime, File::from(control)).map_err(Error::ControlSocket)?;
    let mut exit = pin!(wait_for_exit(signals, pid));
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
        Some(Incoming::Control(Message::RequestOpenSubtitle)) => Ok(Some(SelectionKind::Subtitle)),
        Some(Incoming::Control(Message::WorkerError(message))) => {
            Err(Error::WorkerFailed(message))
        }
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
            // Discard requests received while a chooser is already pending.
            while receive_request(control).await?.is_some() {}
            Ok::<(), Error>(())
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
        let (reply, subtitle) = match picked {
            Ok(Some(descriptor)) => match kind {
                SelectionKind::Video => return Ok(WorkerOutcome::Replace(descriptor)),
                SelectionKind::Subtitle => (Message::SubtitleDescriptor, Some(descriptor)),
            },
            Ok(None) => (Message::SelectionCancelled, None),
            Err(error) => (Message::SelectionFailed(error), None),
        };
        runtime
            .timeout(
                CONTROL_SEND_TIMEOUT,
                control.write_with(|socket| {
                    protocol::send_control(socket, reply.clone(), subtitle.as_ref().map(AsFd::as_fd))
                }),
            )
            .await
            .map_err(|_| Error::ControlSocket(io::ErrorKind::TimedOut.into()))?
            .map_err(Error::ControlSocket)?;
    }
    Ok(WorkerOutcome::Closing)
}

fn confirm_worker_ready(control: &OwnedFd) -> Result<(), Error> {
    let incoming = protocol::receive_control(control, protocol::Sender::Worker)
        .map_err(Error::ControlSocket)?;
    match incoming {
        Some(protocol::Incoming::Control(protocol::Message::Ready)) => Ok(()),
        Some(protocol::Incoming::Control(protocol::Message::WorkerError(message))) => {
            Err(Error::WorkerFailed(message))
        }
        _ => Err(Error::MissingReady),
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
            CLEAR_ENV | SANDBOX | NO_NETWORK | WATCH_BUS | NOTIFY_START,
            &options,
        )
        .await
        .map_err(Error::from)
}

enum PlayerEvent {
    Started,
    Exited(u32),
}

async fn player_event(signals: &mut SignalStream<'_>, pid: u32) -> Result<PlayerEvent, Error> {
    loop {
        let signal = poll_fn(|context| Pin::new(&mut *signals).poll_next(context))
            .await
            .ok_or(Error::PortalDisconnected)?;
        let header = signal.header();
        let kind = header.member().map(|name| name.as_str());
        if !matches!(kind, Some("SpawnStarted" | "SpawnExited")) {
            continue;
        }

        let (signal_pid, value) = signal.body().deserialize::<(u32, u32)>()?;
        if signal_pid == pid {
            return Ok(if kind == Some("SpawnStarted") {
                PlayerEvent::Started
            } else {
                PlayerEvent::Exited(value)
            });
        }
    }
}

async fn wait_for_exit(signals: &mut SignalStream<'_>, pid: u32) -> Result<u32, Error> {
    loop {
        if let PlayerEvent::Exited(status) = player_event(signals, pid).await? {
            return Ok(status);
        }
    }
}

fn exit_result(status: u32) -> Result<(), Error> {
    if status == 0 {
        Ok(())
    } else {
        Err(Error::PlayerExited(status))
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
            portal.spawn_signal(pid, SIGKILL, true).await?;
            runtime
                .timeout(TERMINATION_GRACE, wait_for_exit(signals, pid))
                .await
                .map_err(|_| Error::ShutdownTimedOut)?
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, os::fd::AsRawFd};

    use super::*;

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
            assert_eq!(fds.len(), 2);
            assert_eq!(envs.len(), 2);
            assert_eq!(envs["LANG"], "C.UTF-8");
            assert!(envs["WAYLAND_DISPLAY"].starts_with("wayland-"));
            assert_eq!(
                flags,
                CLEAR_ENV | SANDBOX | NO_NETWORK | WATCH_BUS | NOTIFY_START
            );
            assert_eq!(
                options["sandbox-flags"].downcast_ref::<u32>()?,
                SHARE_DISPLAY | SHARE_SOUND | SHARE_GPU,
            );
            protocol::validate_control_socket(&fds[&protocol::CONTROL_FD])
                .map_err(|error| zbus::fdo::Error::Failed(error.to_string()))?;
            let video = &fds[&protocol::VIDEO_FD];
            let mut text = String::new();
            use std::io::Read;
            let descriptor = video.as_fd().try_clone_to_owned().unwrap();
            File::from(descriptor).read_to_string(&mut text).unwrap();
            assert!(text.starts_with("Name:"));
            Ok(42)
        }
    }

    #[test]
    #[ignore = "run inside a private dbus-run-session"]
    fn spawn_sends_video_descriptor_over_dbus_without_its_path() {
        zbus::block_on(async {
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
            let (_, worker) = protocol::control_socket_pair().unwrap();
            let video = File::open("/proc/self/status").unwrap().into();
            let fds = spawn_descriptors(&worker, Some(&video));
            assert_eq!(spawn_player(&portal, &fds).await.unwrap(), 42);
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
                    SelectionKind::Subtitle => Err(SelectionError::FileUnavailable),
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
        assert!(matches!(
            confirm_worker_ready(&launcher),
            Err(Error::WorkerFailed(message)) if message == "libmpv initialization failed"
        ));
    }

    #[test]
    fn video_selection_supplies_only_a_fixed_inherited_descriptor() {
        zbus::block_on(async {
            let runtime = SharedRuntime::current().unwrap();
            let (launcher, worker) = protocol::control_socket_pair().unwrap();
            let launcher = AsyncIo::new(&runtime, File::from(launcher)).unwrap();
            protocol::send_control(&worker, Message::RequestOpenVideo, None).unwrap();

            let outcome = serve_requests(&launcher, &runtime, async |kind| {
                assert!(matches!(kind, SelectionKind::Video));
                Ok(Some(File::open("/proc/self/status").unwrap().into()))
            })
            .await
            .unwrap();
            let WorkerOutcome::Replace(video) = outcome else {
                panic!("Expected a replacement worker");
            };
            let (_, new_worker) = protocol::control_socket_pair().unwrap();
            let descriptors = spawn_descriptors(&new_worker, Some(&video));
            assert_eq!(descriptors.len(), 2);
            assert_eq!(
                descriptors[&protocol::VIDEO_FD].as_raw_fd(),
                video.as_raw_fd()
            );
            assert_eq!(
                descriptors[&protocol::CONTROL_FD].as_raw_fd(),
                new_worker.as_raw_fd()
            );
        });
    }
}
