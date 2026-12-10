//! Access to the Flatpak Spawn portal over the sandbox's filtered session bus.

use std::{fmt, path::Path, time::Duration};

use zbus::{Address, Connection, address::Transport, connection::Builder};

const MINIMUM_PORTAL_VERSION: u32 = 4;
const PORTAL_METHOD_TIMEOUT: Duration = Duration::from_secs(5);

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
}

#[derive(Debug)]
pub(crate) enum Error {
    OutsideFlatpak,
    InvalidSessionBus,
    UnsupportedPortal(u32),
    Portal(zbus::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutsideFlatpak => formatter.write_str("Run the launcher through Flatpak."),
            Self::InvalidSessionBus => formatter.write_str("The Unix session bus is unavailable."),
            Self::UnsupportedPortal(version) => {
                write!(
                    formatter,
                    "Flatpak Spawn portal version {version} is too old."
                )
            }
            Self::Portal(error) => write!(formatter, "Flatpak Spawn portal error: {error}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<zbus::Error> for Error {
    fn from(error: zbus::Error) -> Self {
        Self::Portal(error)
    }
}

pub(crate) async fn check_portal() -> Result<(), Error> {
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

    let connection: Connection = Builder::address(address)
        .method_timeout(PORTAL_METHOD_TIMEOUT)
        .build()
        .await?;
    let portal = FlatpakProxy::new(&connection).await?;
    let version = portal.version().await?;
    if version < MINIMUM_PORTAL_VERSION {
        return Err(Error::UnsupportedPortal(version));
    }
    portal.supports().await?;
    Ok(())
}
