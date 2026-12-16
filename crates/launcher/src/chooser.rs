//! Direct access to the desktop FileChooser portal.

use std::{
    cell::Cell,
    collections::HashMap,
    fmt::Write,
    fs::File,
    future::poll_fn,
    io::Read,
    os::fd::{AsRawFd, OwnedFd},
    path::PathBuf,
    pin::Pin,
    time::Duration,
};

use protocol::SelectionError;
use rustix::fs::{FileType, Mode, OFlags, fstat, open};
use url::Url;
use zbus::{Array, Connection, ObjectPath, OwnedObjectPath, Variant, export::futures_core::Stream};
use zruntime::SharedRuntime;

const RESPONSE_TIMEOUT: Duration = Duration::from_secs(300);
const SUBTITLE_EXTENSIONS: &[&str] = &["srt", "ass", "ssa"];
const AUDIO_EXTENSIONS: &[&str] = &["m4a", "aac", "mp3", "flac"];
const MAX_URI_BYTES: usize = 16 * 1024;
const MAX_RESPONSE_BYTES: usize = 32 * 1024;

#[zbus::proxy(
    interface = "org.freedesktop.portal.FileChooser",
    default_service = "org.freedesktop.portal.Desktop",
    default_path = "/org/freedesktop/portal/desktop"
)]
trait FileChooser {
    fn open_file(
        &self,
        parent_window: &str,
        title: &str,
        options: &HashMap<&str, Variant<'_>>,
    ) -> zbus::Result<OwnedObjectPath>;
}

#[zbus::proxy(
    interface = "org.freedesktop.portal.Request",
    default_service = "org.freedesktop.portal.Desktop",
    assume_defaults = false
)]
trait Request {
    fn close(&self) -> zbus::Result<()>;
}

#[derive(Clone, Copy)]
pub enum SelectionKind {
    Video,
    Subtitle,
    Audio,
}

/// Serializes FileChooser calls on the launcher's filtered session bus.
pub struct Chooser<'bus> {
    connection: &'bus Connection,
    file_chooser: FileChooserProxy<'bus>,
    runtime: &'bus SharedRuntime,
}

impl<'bus> Chooser<'bus> {
    pub async fn new(
        connection: &'bus Connection,
        runtime: &'bus SharedRuntime,
    ) -> Result<Self, SelectionError> {
        let file_chooser = FileChooserProxy::new(connection)
            .await
            .map_err(|_| SelectionError::PortalUnavailable)?;
        Ok(Self {
            connection,
            file_chooser,
            runtime,
        })
    }

    /// Return a file descriptor on success and None when the user cancels.
    pub async fn select(&mut self, kind: SelectionKind) -> Result<Option<OwnedFd>, SelectionError> {
        let unavailable = SelectionError::PortalUnavailable;
        let token = request_token().ok_or(unavailable)?;
        let sender = self.connection.unique_name().ok_or(unavailable)?;
        let sender = sender.as_str().strip_prefix(':').ok_or(unavailable)?;
        let request_path = format!(
            "/org/freedesktop/portal/desktop/request/{}/{token}",
            sender.replace('.', "_")
        );
        let request = request_proxy(self.connection, &request_path)
            .await
            .map_err(|_| unavailable)?;
        // The portal can emit Response before OpenFile returns.
        let mut responses = request
            .inner()
            .receive_signal("Response")
            .await
            .map_err(|_| unavailable)?;

        let (title, options) = request_options(kind, &token);
        let handle = self.file_chooser.open_file("", title, &options).await;
        match handle {
            Ok(handle) if handle.as_str() == request_path => {}
            _ => {
                let _ = request.close().await;
                return Err(unavailable);
            }
        }

        let response = self
            .runtime
            .timeout(
                RESPONSE_TIMEOUT,
                poll_fn(|context| Pin::new(&mut responses).poll_next(context)),
            )
            .await;
        let Ok(Some(message)) = response else {
            let _ = request.close().await;
            return Err(unavailable);
        };

        let body = message.body();
        if body.len() > MAX_RESPONSE_BYTES {
            return Err(SelectionError::InvalidSelection);
        }
        let (status, results) = body
            .deserialize::<(u32, HashMap<&str, Variant<'_>>)>()
            .map_err(|_| unavailable)?;
        match status {
            0 => {
                let uris = results
                    .get("uris")
                    .and_then(|value| value.downcast_ref::<&Array<'_>>().ok())
                    .ok_or(SelectionError::InvalidSelection)?;
                let [uri] = uris.inner() else {
                    return Err(SelectionError::InvalidSelection);
                };
                let uri = uri
                    .downcast_ref::<&str>()
                    .map_err(|_| SelectionError::InvalidSelection)?;
                let path = selected_path(uri)?;
                let supported = match kind {
                    SelectionKind::Video => true,
                    SelectionKind::Subtitle => has_extension(&path, SUBTITLE_EXTENSIONS),
                    SelectionKind::Audio => has_extension(&path, AUDIO_EXTENSIONS),
                };
                if !supported {
                    return Err(SelectionError::InvalidSelection);
                }
                let (descriptor, size) = open_selection(&path)?;
                if matches!(kind, SelectionKind::Subtitle) && size > protocol::MAX_SUBTITLE_BYTES {
                    return Err(SelectionError::InvalidSelection);
                }
                Ok(Some(descriptor))
            }
            1 => Ok(None),
            _ => Err(unavailable),
        }
    }
}

async fn request_proxy<'bus>(
    connection: &'bus Connection,
    path: &str,
) -> zbus::Result<RequestProxy<'bus>> {
    RequestProxy::builder(connection)
        .path(ObjectPath::try_from(path)?.into_owned())
        .build()
        .await
}

fn request_token() -> Option<String> {
    let mut random = [0_u8; 16];
    File::open("/dev/urandom")
        .ok()?
        .read_exact(&mut random)
        .ok()?;
    let mut token = String::with_capacity("video_player_".len() + random.len() * 2);
    token.push_str("video_player_");
    for byte in random {
        write!(token, "{byte:02x}").ok()?;
    }
    Some(token)
}

fn request_options(kind: SelectionKind, token: &str) -> (&'static str, HashMap<&str, Variant<'_>>) {
    let (title, filters) = match kind {
        SelectionKind::Video => (
            "Open video",
            vec![(
                "MP4 and MKV videos",
                vec![(0_u32, "*.[mM][pP]4"), (0, "*.[mM][kK][vV]")],
            )],
        ),
        SelectionKind::Audio => (
            "Open audio track",
            vec![(
                "M4A, AAC, MP3 and FLAC audio",
                vec![
                    (0, "*.[mM]4[aA]"),
                    (0, "*.[aA][aA][cC]"),
                    (0, "*.[mM][pP]3"),
                    (0, "*.[fF][lL][aA][cC]"),
                ],
            )],
        ),
        SelectionKind::Subtitle => (
            "Open subtitles",
            vec![
                ("SRT subtitles", vec![(0, "*.[sS][rR][tT]")]),
                ("ASS subtitles", vec![(0, "*.[aA][sS][sS]")]),
                ("SSA subtitles", vec![(0, "*.[sS][sS][aA]")]),
            ],
        ),
    };
    (
        title,
        HashMap::from([
            ("handle_token", Variant::from(token)),
            ("multiple", Variant::from(false)),
            ("directory", Variant::from(false)),
            ("writable", Variant::from(false)),
            ("filters", Variant::new(filters)),
        ]),
    )
}

fn selected_path(uri: &str) -> Result<PathBuf, SelectionError> {
    let invalid = SelectionError::InvalidSelection;
    if uri.len() > MAX_URI_BYTES {
        return Err(invalid);
    }
    let invalid_syntax = Cell::new(false);
    let parsed = Url::options()
        .syntax_violation_callback(Some(&|_| invalid_syntax.set(true)))
        .parse(uri)
        .map_err(|_| invalid)?;
    if invalid_syntax.get()
        || parsed.scheme() != "file"
        || parsed.host().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
        || uri
            .as_bytes()
            .windows(3)
            .any(|bytes| bytes.eq_ignore_ascii_case(b"%2f"))
    {
        return Err(invalid);
    }
    let path = parsed.to_file_path().map_err(|()| invalid)?;
    if !path.is_absolute() || path.as_os_str().as_encoded_bytes().contains(&0) {
        return Err(invalid);
    }
    Ok(path)
}

fn has_extension(path: &std::path::Path, supported: &[&str]) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            supported
                .iter()
                .any(|supported| extension.eq_ignore_ascii_case(supported))
        })
}

/// Open a local file forwarded by Flatpak with the same checks as a chooser result.
pub fn open_video(path: &std::path::Path) -> Result<OwnedFd, SelectionError> {
    open_selection(path).map(|(file, _)| file)
}

fn open_selection(path: &std::path::Path) -> Result<(OwnedFd, u64), SelectionError> {
    let unavailable = SelectionError::FileUnavailable;
    // Pin the inode before opening it for I/O so device drivers are never invoked.
    let candidate = open(
        path,
        OFlags::PATH | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::empty(),
    )
    .map_err(|_| unavailable)?;
    let candidate_metadata = fstat(&candidate).map_err(|_| unavailable)?;
    if FileType::from_raw_mode(candidate_metadata.st_mode) != FileType::RegularFile {
        return Err(unavailable);
    }

    let descriptor = open(
        format!("/proc/self/fd/{}", candidate.as_raw_fd()),
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK,
        Mode::empty(),
    )
    .map_err(|_| unavailable)?;
    let metadata = fstat(&descriptor).map_err(|_| unavailable)?;
    if FileType::from_raw_mode(metadata.st_mode) != FileType::RegularFile
        || metadata.st_dev != candidate_metadata.st_dev
        || metadata.st_ino != candidate_metadata.st_ino
    {
        return Err(unavailable);
    }
    let size = u64::try_from(metadata.st_size).map_err(|_| unavailable)?;
    Ok((descriptor, size))
}

#[cfg(test)]
mod tests {
    use std::{
        fs, io,
        os::unix::fs::{DirBuilderExt, PermissionsExt, symlink},
        path::Path,
    };

    use rustix::{
        fs::{CWD, fcntl_getfl, mknodat},
        io::{FdFlags, fcntl_getfd},
    };

    use super::*;

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> io::Result<Self> {
            let token = request_token().ok_or_else(|| io::Error::other("Missing test token"))?;
            let path = std::env::temp_dir().join(token);
            fs::DirBuilder::new().mode(0o700).create(&path)?;
            Ok(Self(path))
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn file_url(path: &Path) -> Url {
        Url::from_file_path(path).unwrap()
    }

    struct TestPortal {
        uri: String,
        video_requests: std::sync::atomic::AtomicUsize,
    }

    #[zbus::interface(name = "org.freedesktop.portal.FileChooser")]
    impl TestPortal {
        async fn open_file(
            &self,
            parent_window: &str,
            title: &str,
            options: HashMap<&str, Variant<'_>>,
            #[zbus(header)] header: zbus::message::Header<'_>,
            #[zbus(connection)] connection: &Connection,
        ) -> zbus::fdo::Result<OwnedObjectPath> {
            assert!(parent_window.is_empty());
            for key in ["multiple", "directory", "writable"] {
                assert!(!options[key].downcast_ref::<bool>()?);
            }
            let filters = options["filters"].downcast_ref::<&Array<'_>>()?;
            assert_eq!(filters.element_signature().to_string(), "(sa(us))");
            let token = options["handle_token"].downcast_ref::<&str>()?;
            assert!(token.starts_with("video_player_"));
            let destination = header.sender().unwrap();
            let sender = destination
                .as_str()
                .trim_start_matches(':')
                .replace('.', "_");
            let path = OwnedObjectPath::try_from(format!(
                "/org/freedesktop/portal/desktop/request/{sender}/{token}"
            ))?;
            let (status, results) = match title {
                "Open video" => {
                    assert_eq!(filters.inner().len(), 1);
                    match self
                        .video_requests
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                    {
                        0 => (
                            0_u32,
                            HashMap::from([("uris", Variant::new(vec![self.uri.as_str()]))]),
                        ),
                        1 => (
                            0,
                            HashMap::from([("uris", Variant::new(vec![self.uri.as_str(); 2]))]),
                        ),
                        _ => (2, HashMap::new()),
                    }
                }
                "Open subtitles" => {
                    assert_eq!(filters.inner().len(), 3);
                    (1, HashMap::new())
                }
                _ => panic!("Unexpected chooser title: {title}"),
            };
            connection
                .emit_signal(
                    Some(destination),
                    &*path,
                    "org.freedesktop.portal.Request",
                    "Response",
                    &(status, results),
                )
                .await?;
            Ok(path)
        }
    }

    #[test]
    #[ignore = "run inside a private dbus-run-session"]
    fn receives_response_emitted_before_open_file_returns() -> Result<(), Box<dyn std::error::Error>>
    {
        let directory = TestDirectory::new()?;
        let path = directory.0.join("movie.mp4");
        fs::write(&path, b"selected video")?;
        zbus::block_on(async {
            let runtime = SharedRuntime::current()?;
            let _portal = zbus::connection::Builder::session()
                .name("org.freedesktop.portal.Desktop")
                .serve_at(
                    "/org/freedesktop/portal/desktop",
                    TestPortal {
                        uri: file_url(&path).into(),
                        video_requests: Default::default(),
                    },
                )
                .build()
                .await?;
            let connection = zbus::connection::Builder::session()
                .method_timeout(Duration::from_secs(2))
                .build()
                .await?;
            let mut chooser = Chooser::new(&connection, &runtime).await.unwrap();
            runtime
                .timeout(Duration::from_secs(2), async {
                    let descriptor = chooser.select(SelectionKind::Video).await.unwrap().unwrap();
                    let mut loaded = String::new();
                    File::from(descriptor).read_to_string(&mut loaded).unwrap();
                    assert_eq!(loaded, "selected video");
                    assert!(
                        chooser
                            .select(SelectionKind::Subtitle)
                            .await
                            .unwrap()
                            .is_none()
                    );
                    assert_eq!(
                        chooser.select(SelectionKind::Video).await.unwrap_err(),
                        SelectionError::InvalidSelection,
                    );
                    assert_eq!(
                        chooser.select(SelectionKind::Video).await.unwrap_err(),
                        SelectionError::PortalUnavailable,
                    );
                })
                .await
                .unwrap();
            Ok(())
        })
    }

    #[test]
    fn checks_uri_syntax_and_decodes_local_paths() {
        for (uri, path) in [
            (
                "file:///run/user/1000/doc/abc/video.mp4",
                "/run/user/1000/doc/abc/video.mp4",
            ),
            (
                "file:///tmp/space%20%25%20%E2%98%83%23%3F.mkv",
                "/tmp/space % ☃#?.mkv",
            ),
            ("file:///tmp/%252f.mp4", "/tmp/%2f.mp4"),
        ] {
            assert_eq!(selected_path(uri), Ok(PathBuf::from(path)), "{uri}");
        }
        for uri in [
            "https://example.com/video.mp4",
            "file://remote/video.mp4",
            "file://user:pass@localhost/video.mp4",
            "file:///tmp/video.mp4?query",
            "file:///tmp/video.mp4#fragment",
            "file:video.mp4",
            "file:/tmp/video.mp4",
            "file:///tmp/space here.mp4",
            "file:///tmp/new\nline.mp4",
            "file:///tmp/invalid%xx.mp4",
            "file:///tmp/null%00.mp4",
            "file:///tmp/encoded%2Fseparator.mp4",
            "file:///tmp/encoded%2fseparator.mp4",
        ] {
            assert_eq!(
                selected_path(uri),
                Err(SelectionError::InvalidSelection),
                "{uri}"
            );
        }
        let oversized = format!("file:///{}", "a".repeat(MAX_URI_BYTES));
        assert_eq!(
            selected_path(&oversized),
            Err(SelectionError::InvalidSelection)
        );
    }

    #[test]
    fn track_suffix_validation_is_case_insensitive_and_restricted() {
        for name in ["film.srt", "film.Ass", "film.SSA"] {
            assert!(has_extension(Path::new(name), SUBTITLE_EXTENSIONS));
        }
        for name in ["film", "film.sup", "film.idx", "film.srt.mkv"] {
            assert!(!has_extension(Path::new(name), SUBTITLE_EXTENSIONS));
        }
        for name in ["dub.M4A", "dub.aac", "dub.Mp3", "dub.fLaC"] {
            assert!(has_extension(Path::new(name), AUDIO_EXTENSIONS));
        }
        for name in ["dub", "dub.wav", "dub.mp3.mkv"] {
            assert!(!has_extension(Path::new(name), AUDIO_EXTENSIONS));
        }
    }

    #[test]
    fn opens_only_read_only_regular_descriptors() -> io::Result<()> {
        let directory = TestDirectory::new()?;
        let regular = directory.0.join(format!("{} ☃ # %.mkv", "a".repeat(220)));
        fs::write(&regular, b"test video")?;
        let (descriptor, size) = open_selection(&regular).unwrap();
        assert_eq!(size, 10);
        assert!(fcntl_getfd(&descriptor)?.contains(FdFlags::CLOEXEC));
        assert_eq!(fcntl_getfl(&descriptor)? & OFlags::ACCMODE, OFlags::RDONLY);
        let mut content = Vec::new();
        File::from(descriptor).read_to_end(&mut content)?;
        assert_eq!(content, b"test video");

        let link = directory.0.join("link");
        symlink(&regular, &link)?;
        let fifo = directory.0.join("fifo");
        mknodat(CWD, &fifo, FileType::Fifo, Mode::RUSR, 0)?;
        for path in [&directory.0, &link, &fifo, &directory.0.join("missing")] {
            assert_eq!(
                open_selection(path).unwrap_err(),
                SelectionError::FileUnavailable,
                "{path:?}"
            );
        }
        assert_eq!(
            open_selection(Path::new("/dev/null")).unwrap_err(),
            SelectionError::FileUnavailable,
        );
        let inaccessible = directory.0.join("inaccessible");
        fs::write(&inaccessible, b"private")?;
        fs::set_permissions(&inaccessible, fs::Permissions::from_mode(0o000))?;
        if File::open(&inaccessible)
            .is_err_and(|error| error.kind() == io::ErrorKind::PermissionDenied)
        {
            assert_eq!(
                open_selection(&inaccessible).unwrap_err(),
                SelectionError::FileUnavailable,
            );
        }
        Ok(())
    }
}
