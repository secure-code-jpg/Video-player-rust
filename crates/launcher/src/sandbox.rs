//! Access to the Flatpak Spawn portal over the sandbox's filtered session bus.

use std::{
    collections::HashMap,
    fmt,
    future::poll_fn,
    os::fd::{AsFd, OwnedFd},
    path::Path,
    pin::Pin,
    time::Duration,
};

use zbus::{
    Address, Connection, Fd, Variant, address::Transport, connection::Builder,
    export::futures_core::Stream, proxy::SignalStream,
};
use zruntime::SharedRuntime;

const MINIMUM_PORTAL_VERSION: u32 = 4;
const PORTAL_METHOD_TIMEOUT: Duration = Duration::from_secs(5);
const STARTUP_TIMEOUT: Duration = Duration::from_secs(10);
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
    MissingReady,
    PortalDisconnected,
    PlayerExited(u32),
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
            Self::PortalDisconnected => {
                formatter.write_str("The Flatpak Spawn portal disconnected.")
            }
            Self::PlayerExited(status) => {
                write!(
                    formatter,
                    "The sandboxed player failed with wait status {status}."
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
    let (control, worker_control) =
        protocol::control_socket_pair().map_err(Error::ControlSocket)?;
    let descriptors = HashMap::from([(protocol::CONTROL_FD, Fd::Borrowed(worker_control.as_fd()))]);
    let pid = spawn_player(&portal, &descriptors).await?;
    drop(descriptors);
    drop(worker_control);
    match runtime
        .timeout(STARTUP_TIMEOUT, player_event(&mut signals, pid))
        .await
    {
        Ok(Ok(PlayerEvent::Started)) => {
            if let Err(error) = confirm_worker_ready(&control) {
                drop(control);
                stop_player(&portal, &mut signals, pid, &runtime).await;
                return Err(error);
            }
            exit_result(wait_for_exit(&mut signals, pid).await?)
        }
        Ok(Ok(PlayerEvent::Exited(status))) => {
            exit_result(status)?;
            confirm_worker_ready(&control)
        }
        Ok(Err(error)) => Err(error),
        Err(_) => {
            drop(control);
            stop_player(&portal, &mut signals, pid, &runtime).await;
            Err(Error::StartupTimedOut)
        }
    }
}

fn confirm_worker_ready(control: &OwnedFd) -> Result<(), Error> {
    let incoming = protocol::receive_control(control, protocol::Sender::Worker)
        .map_err(Error::ControlSocket)?;
    match incoming {
        Some(protocol::Incoming::Control(protocol::Message::Ready)) => Ok(()),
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
) {
    if !matches!(
        runtime
            .timeout(TERMINATION_GRACE, wait_for_exit(signals, pid))
            .await,
        Ok(Ok(_))
    ) {
        let _ = portal.spawn_signal(pid, SIGKILL, true).await;
        let _ = runtime
            .timeout(TERMINATION_GRACE, wait_for_exit(signals, pid))
            .await;
    }
}
