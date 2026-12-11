# Implementation checklist

Execute tasks in order. Verify each task before continuing.

## **Phase 1 — Project initialisation**

- [x] **T001.** Initialise an empty Git repository.

- [x] **T002.** Create `README.md` describing the project's purpose.

- [x] **T003.** Create `AGENTS.md` containing the mandatory AI coding rules.

- [x] **T004.** Create `SECURITY.md` describing the security architecture.

- [x] **T005.** Create `TASKS.md` containing this implementation checklist.

- [x] **T006.** Create `DEPENDENCIES.md` containing approved libraries, versions, features, licences and upstream URLs.

- [x] **T007.** Create `BENCHMARKS.md` for performance measurements.

- [x] **T008.** Create `THREAT_MODEL.md` identifying trusted and untrusted components.

- [x] **T009.** Select a project licence compatible with the chosen MPV and FFmpeg builds.

- [x] **T010.** Verify the latest stable Rust compiler.

- [x] **T011.** Pin the compiler in `rust-toolchain.toml`.

- [x] **T012.** Create a Cargo workspace using Rust edition 2024.

- [x] **T013.** Create separate launcher and player packages.

- [x] **T014.** Create a small shared IPC package containing no GUI or multimedia dependencies.

- [x] **T015.** Configure compilation warnings and Clippy.

- [x] **T016.** Create `.gitignore`, excluding build artifacts, temporary files and test media that should not enter source control.

- [x] **T017.** Compile both empty executables and run initial tests.

**Phase completion requirement:** Two independent executables compile without warnings. No multimedia dependencies have been introduced.

## **Phase 2 — Source code organisation**

- [x] **T018.** Establish the following initial directory structure:

```
project/
├── Cargo.toml
├── Cargo.lock
├── rust-toolchain.toml
├── AGENTS.md
├── README.md
├── SECURITY.md
├── THREAT_MODEL.md
├── DEPENDENCIES.md
├── BENCHMARKS.md
├── TASKS.md
├── crates/
│   ├── launcher/
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── main.rs
│   │       ├── portal.rs
│   │       ├── sandbox.rs
│   │       └── files.rs
│   ├── player/
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── main.rs
│   │       ├── playback.rs
│   │       ├── render.rs
│   │       ├── ui.rs
│   │       ├── input.rs
│   │       └── mpv/
│   │           ├── mod.rs
│   │           └── ffi.rs
│   └── protocol/
│       ├── Cargo.toml
│       └── src/
│           └── lib.rs
├── flatpak/
├── tests/
└── tools/
```

- [x] **T019.** Add modules only when their functionality is implemented.

- [x] **T020.** Ensure that the protocol package uses only the standard library unless a justified system-call dependency becomes necessary.

- [x] **T021.** Ensure that the launcher does not depend on the player package.

- [x] **T022.** Ensure that the player does not depend on the launcher package.

- [x] **T023.** Define explicit ownership of files, descriptors, MPV handles and GPU resources.

- [x] **T024.** Define small typed error enums using standard Rust error handling. The initial entry points have no fallible operations. Add each enum with its first caller.

- [x] **T025.** Keep application entry points small.

- [x] **T026.** Review the architecture for unnecessary layers and remove them.

## **Phase 3 — Dependency configuration**

- [x] **T027.** Verify the latest stable egui and eframe releases.

- [x] **T028.** Add eframe with default features disabled.

- [x] **T029.** Enable only the required Wayland, Glow and font features.

- [x] **T030.** Use eframe's egui re-export where practical.

- [x] **T031.** Use eframe's Glow integration rather than creating a second OpenGL abstraction.

- [x] **T032.** Add `zbus` exclusively to the launcher.

- [x] **T033.** Select the smallest supported zbus feature configuration that provides the necessary D-Bus client functionality.

- [x] **T034.** Add the `url` library exclusively to the launcher.

- [x] **T035.** Disable unnecessary optional URL library features.

- [x] **T036.** Add `rustix` with only the required system-call features.

- [x] **T037.** Generate and commit `Cargo.lock`.

- [x] **T038.** Inspect dependency features:

```
cargo tree --workspace -e features
```

- [x] **T039.** Inspect duplicate dependencies:

```
cargo tree --workspace --duplicates
```

- [x] **T040.** Investigate every unexpected dependency. Check the active Linux build separately from optional and cross-platform packages recorded in the lockfile.

- [x] **T041.** Verify that the application does not enable X11, WGPU, clipboard integration, browser link handling or persistence through the egui dependency graph.

- [x] **T042.** Audit all resolved dependencies for known vulnerabilities.

- [x] **T043.** Record the complete dependency inventory.

**Phase completion requirement:** Every direct dependency has an explicit purpose. No prohibited application feature is enabled.

## **Phase 4 — Minimal Flatpak packaging**

- [x] **T044.** Verify the latest maintained Freedesktop runtime branch.

- [x] **T045.** Select `org.freedesktop.Platform` rather than a full GNOME or KDE runtime.

- [x] **T046.** Select the matching `org.freedesktop.Sdk`.

- [x] **T047.** Select the matching Rust stable SDK extension.

- [x] **T048.** Verify the compiler version provided by that extension. The Freedesktop 26.08 extension provided Rust 1.98.0 in the hosted probe. The application build still requires the pinned Rust 1.100.1.

- [x] **T049.** Select a unique permanent application ID.

- [x] **T050.** Create the Flatpak manifest. The build downloads checksummed Rust 1.100.1 components and restores locked crate sources before compiling offline inside the SDK.

- [x] **T051.** Configure the launcher as the application's entry point.

- [x] **T052.** Package the player as a separate executable under `/app/bin/`.

- [x] **T053.** Configure only the proposed necessary runtime permissions:

```
finish-args:
  - --socket=wayland
  - --socket=pulseaudio
  - --device=dri
```

- [x] **T054.** Do not grant network sharing.

- [x] **T055.** Do not grant home, host or Downloads filesystem access.

- [x] **T056.** Do not grant X11 or fallback-X11 access.

- [x] **T057.** Do not grant unrestricted session or system D-Bus access.

- [x] **T058.** Do not grant microphone or other additional device permissions explicitly.

- [x] **T059.** Create a minimal desktop entry without file associations or file-path arguments.

- [x] **T060.** Create minimal AppStream metadata.

- [x] **T061.** Build and install the initial Flatpak.

- [x] **T062.** Inspect effective installed permissions using Flatpak's permission inspection commands.

- [x] **T063.** Test the application under a native Wayland session.

Flatpak supplies a sandbox by default, but some application-private directories remain accessible. The worker's more restrictive sandbox must be tested separately.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub+1



## **Phase 5 — Process isolation and supervision**

- [x] **T064.** Inspect the exact installed Flatpak `Spawn` portal interface. The hosted runner reported portal version 7 and supports mask 1.

- [x] **T065.** Implement a minimal typed zbus proxy for the required methods.

- [x] **T066.** Query the supported portal version and capabilities.

- [x] **T067.** Implement restricted sandbox creation. The app requires Flatpak 1.18.6 or later for the patched Spawn portal.

- [x] **T068.** Enable the sandbox and network-isolation spawn flags.

- [x] **T069.** Enable only the necessary sandbox resource-sharing flags for display, sound and GPU.

- [x] **T070.** Do not enable the sandbox flag granting session-bus access.

- [x] **T071.** Use a fixed executable path.

- [x] **T072.** Construct a minimal environment without forwarding arbitrary user environment variables.

- [x] **T073.** Prevent inheritance of unnecessary file descriptors.

- [x] **T074.** Implement explicit file descriptor forwarding.

- [x] **T075.** Implement player startup supervision.

- [x] **T076.** Implement player exit detection.

- [x] **T077.** Implement clean worker termination by closing the private control socket. This task uses the transport from T082–T083 because signalling the Flatpak wrapper first can leave the worker running.

- [x] **T078.** Implement bounded termination time followed by forced termination when necessary. [Installed Flatpak validation](https://github.com/secure-code-jpg/Video-player-rust/actions/runs/48524342170).

- [x] **T079.** Ensure the worker terminates if the launcher disappears.

- [x] **T080.** Test failure when the sandbox portal is unavailable.

- [x] **T081.** Verify that sandbox creation failure never results in unsandboxed playback.

### **Expected security properties**

| Resource                   | Launcher                            | Player |
| -------------------------- | ----------------------------------- | ------ |
| FileChooser portal         | Yes                                 | No     |
| Flatpak Spawn portal       | Yes                                 | No     |
| General session D-Bus      | No                                  | No     |
| Selected media descriptors | Yes                                 | Yes    |
| Unselected personal files  | No                                  | No     |
| Network                    | No                                  | No     |
| Wayland                    | Available if needed                 | Yes    |
| GPU                        | Available through outer permissions | Yes    |
| Audio                      | Available through outer permissions | Yes    |

The launcher must not initialise graphics or audio merely because its outer Flatpak permissions allow access.

**Security gate:** Use a dedicated test worker to attempt prohibited operations. Do not introduce libmpv until the isolation tests pass.

## **Phase 6 — Minimal IPC protocol**

- [x] **T082.** Create a private Unix-domain socket pair between launcher and player.

- [x] **T083.** Use inherited connected descriptors instead of a public filesystem socket.

- [x] **T084.** Define a small protocol version.

- [x] **T085.** Define fixed message types.

- [x] **T086.** Implement bounded message encoding.

- [x] **T087.** Implement bounded message decoding.

- [x] **T088.** Implement descriptor passing using `SCM_RIGHTS` where needed.

- [x] **T089.** Validate the number, type and access mode of received descriptors.

- [x] **T090.** Reject unexpected messages and descriptors.

- [x] **T091.** Implement backpressure, timeouts and disconnect handling.

- [x] **T092.** Test malformed messages, truncated messages, unknown message types and repeated file-selection requests. The transport tests verify packet boundaries. Chooser-level suppression is tracked in T101.

### **Proposed protocol**

| Message               | Direction         | Purpose                    |
| --------------------- | ----------------- | -------------------------- |
| `Ready`               | Player → Launcher | Worker initialised         |
| `RequestOpenVideo`    | Player → Launcher | Request video chooser      |
| `RequestOpenSubtitle` | Player → Launcher | Request subtitle chooser   |
| `SelectionCancelled`  | Launcher → Player | User cancelled selection   |
| `SubtitleDescriptor`  | Launcher → Player | Transfer selected subtitle |
| `SelectionFailed`     | Launcher → Player | Fixed error code           |
| `Shutdown`            | Launcher → Player | Request termination        |
| `Closing`             | Player → Launcher | Application closing        |

Do not permit the player to send arbitrary paths, commands, URLs, D-Bus methods, executable names or MPV property names to the launcher.

Use a maximum application IPC message size of 256 bytes initially. Media content must never pass through the control-message channel.

## **Phase 7 — Secure file selection and URL handling**

- [x] **T093.** Implement a minimal proxy for `org.freedesktop.portal.FileChooser`.

- [x] **T094.** Implement the portal `OpenFile` method.

- [x] **T095.** Implement race-safe subscription to `Request::Response` before sending the request.

- [x] **T096.** Configure single-file selection.

- [x] **T097.** Disable directory selection.

- [x] **T098.** Explicitly request non-writable access.

- [x] **T099.** Configure MP4 and MKV file filters.

- [x] **T100.** Configure separate SRT, ASS and SSA subtitle filters.

- [x] **T101.** Prevent simultaneous or repeated chooser requests.

- [x] **T102.** Handle user cancellation without interrupting current playback.

- [x] **T103.** Handle portal errors using fixed, understandable messages.

- [x] **T104.** Implement URI parsing with `url::Url`.

- [x] **T105.** Accept only the `file` scheme.

- [x] **T106.** Reject remote hosts, credentials, query parameters, fragments and invalid URI forms.

- [x] **T107.** Reject relative paths and invalid decoded path values.

- [x] **T108.** Use the library's file-path conversion functionality instead of manual percent decoding.

- [x] **T109.** Open the selected path with read-only, close-on-exec semantics. Reject non-regular files and avoid blocking on special files.

- [x] **T110.** Validate the opened descriptor rather than relying on a separate pre-open metadata check.

- [x] **T111.** Transfer the descriptor to the worker without exposing the original path. The private D-Bus Spawn test verifies the fixed video descriptor slot and executable arguments. The installed Flatpak worker read the disposable fixture after replacement. [Installed descriptor delivery](https://github.com/secure-code-jpg/Video-player-rust/actions/runs/48568283075)

- [x] **T112.** Verify that the worker cannot reopen the media with write access through `/proc/self/fd` or another available mechanism. The disposable fixture stayed readable and denied a writable reopen with the production Landlock policy active in the installed worker. [Installed write-isolation assertion](https://github.com/secure-code-jpg/Video-player-rust/actions/runs/48568283075)

- [x] **T113.** Test filenames containing spaces, Unicode, percent encoding, unusual characters, long names and encoded separators.

- [x] **T114.** Test document-portal paths, symbolic links, FIFOs, directories and inaccessible files. Native tests cover rejection of symlinks, FIFOs, directories and inaccessible files. The installed Flatpak opened and forwarded a mounted document with Unicode, spaces and reserved URI characters in its filename. [Installed document-portal test](https://github.com/secure-code-jpg/Video-player-rust/actions/runs/48568283075)

### Phase 7 verification

Rust 1.100.1 passed workspace tests, Clippy and formatting. Run the separate D-Bus checks with `dbus-run-session -- cargo test -p launcher --locked -- --ignored`. These checks exercise an immediate portal response, cancellation, malformed results, portal failure and descriptor marshalling. Native IPC tests cover duplicate-request suppression and worker continuity after cancellation.

The chooser explicitly sends `writable=false`. The upstream FileChooser frontend may drop that option before forwarding to its backend. The launcher independently opens the selection read-only, sets close-on-exec and validates the opened descriptor. The installed fixture showed that a read-only inherited descriptor by itself allowed a writable reopen. The worker applies Landlock write and truncate restrictions before Ready. The installed fixture verified that reads still work and the worker is denied writable access.

The installed Flatpak checks passed on GitHub Actions. The Cloud workspace's Bubblewrap and FUSE restrictions prevent running those checks locally. [Phase 7 verification](https://github.com/secure-code-jpg/Video-player-rust/actions/runs/48568283075)

### **URL policy**

| URI                                           | Result                                |
| --------------------------------------------- | ------------------------------------- |
| `file:///run/user/1000/doc/example/video.mp4` | Accept if authorised and valid        |
| `file:///home/user/video.mkv`                 | Accept only if sandbox permits access |
| `https://example.com/video.mp4`               | Reject                                |
| `http://example.com/video.mp4`                | Reject                                |
| `ftp://example.com/video.mp4`                 | Reject                                |
| `smb://server/video.mp4`                      | Reject                                |
| `file://remote-server/video.mp4`              | Reject                                |
| `data:`                                       | Reject                                |
| `javascript:`                                 | Reject                                |

The `url` crate is for URI parsing only. It does not need networking capabilities.

The FileChooser portal returns file URIs through its response mechanism, which makes this design suitable without `ashpd`.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://flatpak.github.io\&sz=32)

XDG Desktop Portal+2



## **Phase 8 — Native MPV and FFmpeg build**

- [x] **T115.** Verify the latest stable MPV and FFmpeg releases. The upstream releases were MPV 0.42.0 and FFmpeg 9.1 on 10 December 2026. [MPV](https://github.com/mpv-player/mpv/releases/tag/v0.42.0) · [FFmpeg](https://ffmpeg.org/download.html)

- [x] **T116.** Inspect which native dependencies are already provided by the selected runtime. The Freedesktop SDK 26.08 inventory is recorded in [DEPENDENCIES.md](DEPENDENCIES.md). [Installed SDK inventory](https://github.com/secure-code-jpg/Video-player-rust/actions/runs/48568283075)

- [x] **T117.** Verify ABI compatibility between all native libraries.

- [x] **T118.** Select the newest security-maintained compatible native components.

- [x] **T119.** Pin external source archives with versions and cryptographic checksums.

- [x] **T120.** Build libmpv without its standalone command-line player.

- [x] **T121.** Enable OpenGL, EGL, Wayland, VA-API and PulseAudio support.

- [x] **T122.** Disable optional scripting engines and external plugin loading.

- [x] **T123.** Disable unused disc, archive, capture, encoding and network functionality wherever upstream supports doing so.

- [x] **T124.** Disable unused graphics and audio backends where possible.

- [x] **T125.** Inspect MPV's resolved Meson configuration.

- [x] **T126.** Inspect the resulting shared library dependencies.

- [x] **T127.** Verify that the native libraries are built with appropriate compiler hardening.

- [x] **T128.** Record the actual enabled and disabled components in `DEPENDENCIES.md`.

The installed Flatpak build passed the native library checks. The C probe compiled against the packaged headers, matched the runtime client API version, and initialized and destroyed a libmpv handle. The dynamic linker resolved all bundled dependencies through `/app/lib`. The check also verified full RELRO with immediate binding, nonexecutable stacks, and the absence of the MPV CLI. [Flatpak verification](https://github.com/secure-code-jpg/Video-player-rust/actions/runs/48574310256)

### **Native functionality policy**

| Component                 | Status                 |
| ------------------------- | ---------------------- |
| libmpv                    | Enable                 |
| Standalone MPV executable | Disable                |
| OpenGL                    | Enable                 |
| EGL                       | Enable                 |
| Wayland                   | Enable                 |
| VA-API                    | Enable                 |
| PulseAudio                | Enable                 |
| Lua                       | Disable                |
| JavaScript                | Disable                |
| C plugins                 | Disable                |
| DVD                       | Disable                |
| Blu-ray                   | Disable                |
| Archive support           | Disable                |
| Video capture             | Disable where possible |
| Network protocols         | Disable where possible |
| ALSA output               | Disable if unnecessary |
| SDL output                | Disable                |
| JACK                      | Disable                |
| CUDA                      | Disable                |
| VDPAU                     | Disable                |
| X11                       | Disable                |
| GLX                       | Disable                |

MPV exposes build-time switches for many of these components. The AI must inspect the selected release's actual Meson options instead of assuming every proposed exclusion is supported.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub+1



## **Phase 9 — Minimal libmpv Rust integration**

- [x] **T129.** Inspect the exact installed libmpv C headers.

- [x] **T130.** Create minimal FFI declarations for only the required functions, constants and structures.

- [x] **T131.** Verify structure layout, alignment, argument types and calling conventions.

- [x] **T132.** Implement MPV handle ownership using RAII.

- [x] **T133.** Check the MPV client API version.

- [x] **T134.** Implement safe MPV initialisation.

- [x] **T135.** Implement typed property access and fixed command wrappers.

- [x] **T136.** Implement MPV event handling without busy polling.

- [x] **T137.** Implement callback registration with correct lifetime management.

- [x] **T138.** Prevent Rust panics from crossing the C ABI boundary.

- [x] **T139.** Handle MPV error codes without exposing arbitrary native error text to the trusted launcher.

- [x] **T140.** Implement media loading through an application-generated descriptor URI such as `fdclose://10`. Define descriptor ownership transfer precisely and ensure each transferred descriptor is consumed only once.

- [x] **T141.** Test seeking on descriptor-backed media and verify large-file support. The packaged libmpv seek probe checked the playback position after seeking to 1.4 seconds in an MP4 whose video packets start beyond 2 GiB.

- [x] **T142.** Implement orderly MPV shutdown.

- [x] **T143.** Test repeated initialisation, playback failure and destruction.

MPV documents both `fd://` and `fdclose://` input mechanisms. The latter transfers responsibility for closing the descriptor, which must be handled carefully to avoid double-close or descriptor reuse vulnerabilities.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://mpv.io\&sz=32)

mpv+1



The installed libmpv 0.42.0 headers report client API 2.6. A C compile check matched the five startup and teardown declarations. The Rust client treats the native handle as opaque, owns it exclusively and terminates it on drop. The Flatpak enables `player/native-mpv` and initializes the client after worker confinement, before Ready. The installed worker fixture initialized, destroyed and recreated the client under confinement, then passed the descriptor delivery, write isolation and mounted document-portal checks. Playback failure testing remains under T143. [Installed Flatpak verification](https://github.com/secure-code-jpg/Video-player-rust/actions/runs/48577690078)

In the pinned build, MPV compiles out `load-scripts` when Lua, JavaScript and C plugins are disabled. The `osc` and `ytdl` options require Lua and are also compiled out. The worker applies the remaining listed options and treats rejection as a startup failure. [MPV option definitions](https://github.com/mpv-player/mpv/blob/v0.42.0/options/options.c)

The worker blocks on the private control socket and a nonblocking Linux event counter. The libmpv callback only signals the counter. Rust catches callback panics and unregisters the callback before releasing its state. The idle-state property and stop command use fixed typed wrappers. The installed fixture verified startup, launcher disconnect and explicit control shutdown. [Event-loop verification](https://github.com/secure-code-jpg/Video-player-rust/actions/runs/48581888201)

The launcher supplies the optional media descriptor at worker startup. The worker opens one read-only file from that slot and builds an `fd://` URI from the owned descriptor. The libmpv client holds access to the descriptor until teardown, then Rust closes the file. The worker forces the FFmpeg demuxer with an initial MOV/Matroska format whitelist. Playback currently uses null audio and video outputs pending the rendering and audio phases. The installed fixture decoded a HEVC clip to completion, rejected malformed media with a numeric error, and verified shutdown and repeated client initialization. [Descriptor playback verification](https://github.com/secure-code-jpg/Video-player-rust/actions/runs/48624241966)

### **MPV security configuration**

Apply and verify the following options against the pinned release:

```
config=no
load-scripts=no
autoload-files=no
access-references=no
embeddedfonts=no
audio-pitch-correction=yes
input-default-bindings=no
input-vo-keyboard=no
osc=no
ytdl=no
save-position-on-quit=no
cache-on-disk=no
```

Do not load:

- User MPV configuration.
- System MPV configuration.
- User shaders.
- Scripts or plugins.
- Automatically discovered subtitles.
- External audio files.
- Playlists.
- External media references.
- Remote resources.
- Embedded fonts.

Any unsupported security-critical option must be investigated. Do not silently ignore an error returned while applying security settings.

## **Phase 10 — Container and codec restrictions**

- [x] **T144.** Establish the final container and codec allowlist.

- [x] **T145.** Validate the actual container format inside the restricted worker rather than trusting filename extensions.

- [x] **T146.** Restrict MPV's available demuxers where supported, accounting for its built-in Matroska demuxer.

- [x] **T147.** Investigate a reduced FFmpeg build supporting only the required media components.

- [x] **T148.** Enable the required video decoders, audio decoders, parsers, hardware acceleration components and filters.

- [x] **T149.** Disable unnecessary FFmpeg demuxers, protocols and decoders where compatible.

- [x] **T150.** Verify that unsupported formats and codecs cannot be decoded, rather than merely hiding them in the interface.

- [x] **T151.** Test the complete allowed format matrix.

The packaged worker admits video through FFmpeg's MOV and Matroska demuxers and applies fixed audio and video decoder lists. Files are probed by content. The installed test decoded each listed audio and video codec in both MP4 and MKV, rejected H.264 in a valid MKV, and rejected AAC in a standalone ADTS file renamed to `.mkv`. FFmpeg still groups WebM with Matroska and related formats with MOV. Separate subtitle loading and Intel hardware verification are tracked in their respective phases. [Installed codec verification](https://github.com/secure-code-jpg/Video-player-rust/actions/runs/48627926200)

### **Video codec allowlist**

| Codec         | Support |
| ------------- | ------- |
| H.264         | No     |
| H.265 / HEVC  | Yes     |
| VP9           | No   |
| AV1           | Yes     |
| MPEG-2        | No      |
| MPEG-4 Part 2 | No      |
| Other codecs  | No      |

### **Audio codec allowlist**

| Codec        | Support  |
| ------------ | -------- |
| AAC          | Yes      |
| MP3          | Yes      |
| Opus         | Yes      |
| FLAC         | Yes      |
| AC3          | Yes|
| E-AC3        | No |
| DTS          | No |
| Other codecs | No       |

FFmpeg provides configuration switches for selectively enabling and disabling components. A reduced build must nevertheless preserve all internal dependencies required by playback and audio pitch correction.&#x20;



MP4 shares demuxing infrastructure with other ISO Base Media and QuickTime formats, while MKV shares infrastructure with WebM. Do not claim strict container isolation until actual format rejection tests demonstrate it.

## **Phase 11 — Intel hardware acceleration**

- [x] **T152.** Verify that the appropriate Intel VA-API runtime driver is available. (Host validation: Intel iHD 26.4.0 initializes successfully; Flatpak Intel VAAPI runtime 26.08 is installed. See [Phase 11 hardware validation](docs/phase-11-intel-hardware-validation.md).)

- [x] **T153.** Verify access to the necessary DRM render device. (Inside the installed Flatpak app sandbox, `/dev/dri/renderD128` exists and passes both `test -r` and `test -w`; see [Phase 11 hardware validation](docs/phase-11-intel-hardware-validation.md).)

- [x] **T154.** Initialise the Wayland-compatible EGL/OpenGL rendering environment.

- [x] **T155.** Configure MPV to attempt direct VA-API hardware decoding.

- [ ] **T156.** Verify hardware decoding using MPV properties and host-side Intel GPU monitoring.

  **Known problem — hardware decoding appears inactive (11 December 2026).** Prioritize this unresolved task before T157–T159 or performance tuning.

  - Environment: Secureblue, native Wayland, Intel Meteor Lake-P (8086:7d45), i915, Freedesktop Flatpak runtime 26.08. Host Intel iHD 26.4.0 and standalone Flatpak VaInfo (iHD 26.3.5) initialize successfully. HEVC Main10 and AV1 hardware decode profiles are advertised. The app sandbox exposes the render node with read/write access checks passing and contains the Intel driver library.
  - Host FFmpeg successfully decoded a 1080p HEVC Main10 sample using VA-API for 20 seconds (480 output frames, zero decode errors). This does not verify the player's decoding path.
  - During maintainer-confirmed active playback, eight samples from an 8.566-second Intel GPU monitoring recording reported 0.00% device Video engine activity despite Render/3D activity (18.07–26.48%). Two additional complete per-client JSON samples also reported 0.00% Video activity for the player and device. Software decoding is strongly suspected, not directly confirmed.
  - Current implementation requests `hwdec=vaapi` in `crates/player/src/mpv/mod.rs`; `crates/player/src/mpv/ffi.rs` observes `hwdec-current`, and `crates/player/src/window.rs` displays a software-decoding indicator. The actual property value and initialization/fallback reason have not been captured. Inspect these files, the Flatpak libmpv/FFmpeg build configuration, and the worker's GPU/EGL setup.
  - Next action: capture the actual `hwdec-current` value and relevant libmpv decoder/VA-API/EGL diagnostics during playback. Identify the failure before changing hardware-decoding settings. Make the smallest corrective change, build and test the Flatpak, and repeat host GPU monitoring on the same HEVC sample. Preserve confinement, codec restrictions, and the existing descriptor-based media handoff; do not add dependencies or permissions without demonstrated need.
  - Completion criteria: demonstrate active hardware decoding via MPV properties and corresponding Intel Video engine activity during playback. Record reproducible evidence. Keep T157 (direct/zero-copy interoperability) and T158 (controlled software fallback) independently unchecked until tested. See [Phase 11 hardware validation](docs/phase-11-intel-hardware-validation.md).

- [ ] **T157.** Verify direct GPU interoperability before claiming zero-copy playback.

- [x] **T158.** Implement software decoding fallback with a small user-visible status when hardware decoding is unavailable.

- [ ] **T159.** Benchmark H.264, HEVC, VP9 and AV1 on supported Intel hardware.

Flatpak provides an Intel VA-API runtime extension, and MPV's OpenGL rendering interface supports hardware-decoding integration with EGL. Actual compatibility depends on the hardware, driver and rendering context.&#x20;


Flatpak documentation+1



The worker requests direct VA-API with a current Wayland EGL context and lets libmpv fall back to software. Rendering uses Glow's default framebuffer. Native frame notifications wake the UI through the same bounded event counter used for client events. The installed Flatpak verified Wayland startup with `DISPLAY` unset, descriptor-backed HEVC playback, and shutdown. Intel driver availability and app-sandbox DRM permission checks have since been recorded (T152–T153). Actual hardware decoding is not demonstrated on the tested Intel system; see the unresolved T156 problem above. Zero-copy remains unverified. [Installed Wayland and playback checks](https://github.com/secure-code-jpg/Video-player-rust/actions/runs/48632829830)

### **Proposed playback configuration**

```
hwdec=vaapi
ao=pulse
interpolation=no
deband=no
```

Do not initially force experimental GPU features or disable standards-compliant decoding checks.

Prefer this rendering path:

\#chatgpt-mermaid-\_r_23j\_{font-family:-apple-system-body,ui-sans-serif,-apple-system,system-ui,"Segoe UI",Helvetica,"Apple Color Emoji",Arial,sans-serif,"Segoe UI Emoji","Segoe UI Symbol";font-size:16px;fill:rgb(237, 237, 237);}@keyframes edge-animation-frame{from{stroke-dashoffset:0;}}@keyframes dash{to{stroke-dashoffset:0;}}#chatgpt-mermaid-\_r_23j\_ .edge-animation-slow{stroke-dasharray:9,5!important;stroke-dashoffset:900;animation:dash 50s linear infinite;stroke-linecap:round;}#chatgpt-mermaid-\_r_23j\_ .edge-animation-fast{stroke-dasharray:9,5!important;stroke-dashoffset:900;animation:dash 20s linear infinite;stroke-linecap:round;}#chatgpt-mermaid-\_r_23j\_ .error-icon{fill:rgb(48, 48, 48);}#chatgpt-mermaid-\_r_23j\_ .error-text{fill:rgb(237, 237, 237);stroke:rgb(237, 237, 237);}#chatgpt-mermaid-\_r_23j\_ .edge-thickness-normal{stroke-width:1px;}#chatgpt-mermaid-\_r_23j\_ .edge-thickness-thick{stroke-width:3.5px;}#chatgpt-mermaid-\_r_23j\_ .edge-pattern-solid{stroke-dasharray:0;}#chatgpt-mermaid-\_r_23j\_ .edge-thickness-invisible{stroke-width:0;fill:none;}#chatgpt-mermaid-\_r_23j\_ .edge-pattern-dashed{stroke-dasharray:3;}#chatgpt-mermaid-\_r_23j\_ .edge-pattern-dotted{stroke-dasharray:2;}#chatgpt-mermaid-\_r_23j\_ .marker{fill:rgb(175, 175, 175);stroke:rgb(175, 175, 175);}#chatgpt-mermaid-\_r_23j\_ .marker.cross{stroke:rgb(175, 175, 175);}#chatgpt-mermaid-\_r_23j\_ svg{font-family:-apple-system-body,ui-sans-serif,-apple-system,system-ui,"Segoe UI",Helvetica,"Apple Color Emoji",Arial,sans-serif,"Segoe UI Emoji","Segoe UI Symbol";font-size:16px;}#chatgpt-mermaid-\_r_23j\_ p{margin:0;}#chatgpt-mermaid-\_r_23j\_ .label{font-family:-apple-system-body,ui-sans-serif,-apple-system,system-ui,"Segoe UI",Helvetica,"Apple Color Emoji",Arial,sans-serif,"Segoe UI Emoji","Segoe UI Symbol";color:rgb(237, 237, 237);}#chatgpt-mermaid-\_r_23j\_ .cluster-label text{fill:rgb(237, 237, 237);}#chatgpt-mermaid-\_r_23j\_ .cluster-label span{color:rgb(237, 237, 237);}#chatgpt-mermaid-\_r_23j\_ .cluster-label span p{background-color:transparent;}#chatgpt-mermaid-\_r_23j\_ .label text,#chatgpt-mermaid-\_r_23j\_ span{fill:rgb(237, 237, 237);color:rgb(237, 237, 237);}#chatgpt-mermaid-\_r_23j\_ .node rect,#chatgpt-mermaid-\_r_23j\_ .node circle,#chatgpt-mermaid-\_r_23j\_ .node ellipse,#chatgpt-mermaid-\_r_23j\_ .node polygon,#chatgpt-mermaid-\_r_23j\_ .node path{fill:rgb(19, 33, 54);stroke:rgb(31, 78, 148);stroke-width:1px;}#chatgpt-mermaid-\_r_23j\_ .rough-node .label text,#chatgpt-mermaid-\_r_23j\_ .node .label text,#chatgpt-mermaid-\_r_23j\_ .image-shape .label,#chatgpt-mermaid-\_r_23j\_ .icon-shape .label{text-anchor:middle;}#chatgpt-mermaid-\_r_23j\_ .node .katex path{fill:#000;stroke:#000;stroke-width:1px;}#chatgpt-mermaid-\_r_23j\_ .rough-node .label,#chatgpt-mermaid-\_r_23j\_ .node .label,#chatgpt-mermaid-\_r_23j\_ .image-shape .label,#chatgpt-mermaid-\_r_23j\_ .icon-shape .label{text-align:center;}#chatgpt-mermaid-\_r_23j\_ .node.clickable{cursor:pointer;}#chatgpt-mermaid-\_r_23j\_ .root .anchor path{fill:rgb(175, 175, 175)!important;stroke-width:0;stroke:rgb(175, 175, 175);}#chatgpt-mermaid-\_r_23j\_ .arrowheadPath{fill:rgb(175, 175, 175);}#chatgpt-mermaid-\_r_23j\_ .edgePath .path{stroke:rgb(175, 175, 175);stroke-width:1px;}#chatgpt-mermaid-\_r_23j\_ .flowchart-link{stroke:rgb(175, 175, 175);fill:none;}#chatgpt-mermaid-\_r_23j\_ .edgeLabel{background-color:rgb(14, 14, 14);text-align:center;}#chatgpt-mermaid-\_r_23j\_ .edgeLabel p{background-color:rgb(14, 14, 14);}#chatgpt-mermaid-\_r_23j\_ .edgeLabel rect{opacity:0.5;background-color:rgb(14, 14, 14);fill:rgb(14, 14, 14);}#chatgpt-mermaid-\_r_23j\_ .labelBkg{background-color:rgba(14, 14, 14, 0.5);}#chatgpt-mermaid-\_r_23j\_ .cluster rect{fill:rgb(48, 48, 48);stroke:rgba(255, 255, 255, 0.15);stroke-width:1px;}#chatgpt-mermaid-\_r_23j\_ .cluster text{fill:rgb(237, 237, 237);}#chatgpt-mermaid-\_r_23j\_ .cluster span{color:rgb(237, 237, 237);}#chatgpt-mermaid-\_r_23j\_ div.mermaidTooltip{position:absolute;text-align:center;max-width:200px;padding:2px;font-family:-apple-system-body,ui-sans-serif,-apple-system,system-ui,"Segoe UI",Helvetica,"Apple Color Emoji",Arial,sans-serif,"Segoe UI Emoji","Segoe UI Symbol";font-size:12px;background:rgb(48, 48, 48);border:1px solid rgba(255, 255, 255, 0.15);border-radius:2px;pointer-events:none;z-index:100;}#chatgpt-mermaid-\_r_23j\_ .flowchartTitleText{text-anchor:middle;font-size:18px;fill:rgb(237, 237, 237);}#chatgpt-mermaid-\_r_23j\_ rect.text{fill:none;stroke-width:0;}#chatgpt-mermaid-\_r_23j\_ .icon-shape,#chatgpt-mermaid-\_r_23j\_ .image-shape{background-color:rgb(14, 14, 14);text-align:center;}#chatgpt-mermaid-\_r_23j\_ .icon-shape p,#chatgpt-mermaid-\_r_23j\_ .image-shape p{background-color:rgb(14, 14, 14);padding:2px;}#chatgpt-mermaid-\_r_23j\_ .icon-shape .label rect,#chatgpt-mermaid-\_r_23j\_ .image-shape .label rect{opacity:0.5;background-color:rgb(14, 14, 14);fill:rgb(14, 14, 14);}#chatgpt-mermaid-\_r_23j\_ .label-icon{display:inline-block;height:1em;overflow:visible;vertical-align:-0.125em;}#chatgpt-mermaid-\_r_23j\_ .node .label-icon path{fill:currentColor;stroke:revert;stroke-width:revert;}#chatgpt-mermaid-\_r_23j\_ .node .neo-node{stroke:rgb(31, 78, 148);}#chatgpt-mermaid-\_r_23j\_ [data-look="neo"].node rect,#chatgpt-mermaid-\_r_23j\_ [data-look="neo"].cluster rect,#chatgpt-mermaid-\_r_23j\_ [data-look="neo"].node polygon{stroke:url(#chatgpt-mermaid-\_r_23j\_-gradient);filter:drop-shadow( 1px 2px 2px rgba(185,185,185,1));}#chatgpt-mermaid-\_r_23j\_ [data-look="neo"].swimlane.cluster rect{filter:none;}#chatgpt-mermaid-\_r_23j\_ [data-look="neo"].node path{stroke:url(#chatgpt-mermaid-\_r_23j\_-gradient);stroke-width:1px;}#chatgpt-mermaid-\_r_23j\_ [data-look="neo"].node .outer-path{filter:drop-shadow( 1px 2px 2px rgba(185,185,185,1));}#chatgpt-mermaid-\_r_23j\_ [data-look="neo"].node .neo-line path{stroke:rgb(31, 78, 148);filter:none;}#chatgpt-mermaid-\_r_23j\_ [data-look="neo"].node circle{stroke:url(#chatgpt-mermaid-\_r_23j\_-gradient);filter:drop-shadow( 1px 2px 2px rgba(185,185,185,1));}#chatgpt-mermaid-\_r_23j\_ [data-look="neo"].node circle .state-start{fill:#000000;}#chatgpt-mermaid-\_r_23j\_ [data-look="neo"].icon-shape .icon{fill:url(#chatgpt-mermaid-\_r_23j\_-gradient);filter:drop-shadow( 1px 2px 2px rgba(185,185,185,1));}#chatgpt-mermaid-\_r_23j\_ [data-look="neo"].icon-shape .icon-neo path{stroke:url(#chatgpt-mermaid-\_r_23j\_-gradient);filter:drop-shadow( 1px 2px 2px rgba(185,185,185,1));}#chatgpt-mermaid-\_r_23j\_ .node text{font-size:14px;font-weight:600;letter-spacing:normal;fill:rgb(153, 206, 255);}#chatgpt-mermaid-\_r_23j\_ .edgeLabels text{font-size:13px;font-weight:600;letter-spacing:-0.08px;fill:rgb(153, 206, 255);}#chatgpt-mermaid-\_r_23j\_ .node tspan[font-weight="normal"],#chatgpt-mermaid-\_r_23j\_ .edgeLabels tspan[font-weight="normal"]{font-weight:600;}#chatgpt-mermaid-\_r_23j\_ .edgeLabel .label rect{opacity:1;rx:13px;ry:13px;fill:rgb(0, 14, 26);stroke:rgb(26, 62, 95);stroke-width:1px;}#chatgpt-mermaid-\_r_23j\_ .node rect,#chatgpt-mermaid-\_r_23j\_ .node circle,#chatgpt-mermaid-\_r_23j\_ .node ellipse,#chatgpt-mermaid-\_r_23j\_ .node polygon,#chatgpt-mermaid-\_r_23j\_ .node path{fill:rgb(0, 40, 77);stroke:rgba(255, 255, 255, 0.1);stroke-width:1px;}#chatgpt-mermaid-\_r_23j\_ .node rect{rx:16px;ry:16px;}#chatgpt-mermaid-\_r_23j\_ .mermaid-decision .label-container{fill:rgb(0, 14, 26);stroke:rgb(26, 62, 95);stroke-dasharray:2,2;}#chatgpt-mermaid-\_r_23j\_ .edgePaths .flowchart-link{stroke:rgb(175, 175, 175);stroke-width:1px;stroke-linecap:round;stroke-linejoin:round;}#chatgpt-mermaid-\_r_23j\_ .marker{fill:rgb(175, 175, 175);stroke:rgb(175, 175, 175);}#chatgpt-mermaid-\_r_23j\_ :root{--mermaid-font-family:-apple-system-body,ui-sans-serif,-apple-system,system-ui,"Segoe UI",Helvetica,"Apple Color Emoji",Arial,sans-serif,"Segoe UI Emoji","Segoe UI Symbol";}Compressed videoFFmpeg / libmpvIntel VA-APIGPU video surfacesOpenGL renderingegui controlsWayland compositor

Avoid this path:

```
GPU decoded frame
    → CPU memory
    → CPU colour conversion
    → GPU texture upload
    → Display
```

GPU-to-CPU frame downloads can significantly increase memory bandwidth and CPU consumption.

## **Phase 12 — egui and GPU rendering**

- [x] **T160.** Create the initial eframe window with the Glow renderer.

- [x] **T161.** Verify native Wayland operation without XWayland.

- [x] **T162.** Create the MPV OpenGL rendering context using the current graphics context and required native display handles.

- [x] **T163.** Integrate MPV rendering through an egui Glow paint callback or equivalent minimal supported integration.

- [x] **T164.** Render video directly into an appropriate framebuffer.

- [ ] **T165.** Preserve the OpenGL state required by both MPV and egui.

- [x] **T166.** Use at most one necessary intermediate video render texture initially.

- [x] **T167.** Allocate render targets only when their required size changes.

- [ ] **T168.** Handle resize, minimisation, HiDPI and fullscreen correctly.

- [x] **T169.** Connect MPV frame-update notifications to event-driven repaint requests.

- [ ] **T170.** Ensure paused and idle playback does not continuously redraw.

- [ ] **T171.** Verify rendering, callback threading and shutdown against the MPV render API requirements.

The player renders into Glow's default framebuffer at its current physical
size. It allocates no intermediate application render target. Before rendering,
the callback disables Glow's blend and scissor state and unbinds its program.
Glow reapplies its paint state after the callback. Installed validation of
resize, fullscreen, minimisation and shared-context behavior remains open.

### **Rendering restrictions**

- No CPU-based video rendering by default.
- No per-frame texture creation.
- No per-frame image cloning.
- No video-frame conversion into egui `ColorImage`.
- No unnecessary framebuffer copies.
- No duplicate graphics contexts unless required.
- No custom video shaders initially.
- No decorative animated effects.
- No unnecessary continuous repaint loop.

MPV's rendering API imposes threading and graphics-context requirements. Follow them strictly rather than calling its render functions from arbitrary threads.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub+1



# **6. User interface specification**

I inspected the [first Cine screenshot](https://raw.githubusercontent.com/diegopvlk/Cine/main/screenshots/video.png?utm_source=chatgpt.com). Its main characteristics are edge-to-edge video, an unobtrusive top bar, a top-left Open button and controls overlaid at the bottom.

Use that layout as inspiration, not Cine's GTK implementation or complete feature set.

## **6.1. Target layout**

```
┌──────────────────────────────────────────────────┐
│ Open ▾                 Player                ×   │
│                                                  │
│                                                  │
│                                                  │
│                                                  │
│                    VIDEO                         │
│                                                  │
│                                                  │
│                                                  │
│                                                  │
│  ◀◀  ▶  ▶▶  Volume  CC       100%          ⛶    │
│  ━━━━━━━━━━━━━━●──────────────────  15:20/45:00 │
└──────────────────────────────────────────────────┘
```

## **6.2. Interface principles**

| Element        | Design                               |
| -------------- | ------------------------------------ |
| Background     | Black or near-black                  |
| Open button    | Top-left corner                      |
| Window title   | Centred, generic application name    |
| Video          | Maximum available window area        |
| Controls       | Bottom overlay                       |
| Timeline       | Thin, simple progress slider         |
| Icons          | Simple monochrome geometry           |
| Text           | Small, readable                      |
| Animations     | None by default                      |
| Blur           | None                                 |
| Shadows        | None unless necessary for legibility |
| Video previews | None                                 |
| Sidebars       | None                                 |
| Playlists      | None                                 |
| Settings pages | None initially                       |

Do not implement thumbnail seeking previews like Cine's screenshot. Those introduce additional decoding, rendering and memory usage.

## **Phase 13 — User interface implementation**

- [x] **T172.** Implement a black empty-player background.

- [x] **T173.** Implement the top-left Open button.

- [x] **T174.** Connect the button to the trusted launcher's file-selection request.

- [x] **T175.** Use native window decorations for the title bar and compositor-supported controls.

- [x] **T176.** Implement a compact bottom control overlay.

- [x] **T177.** Implement the play and pause button.

- [x] **T178.** Implement backward and forward seek buttons.

- [x] **T179.** Implement the volume and mute controls.

- [x] **T180.** Implement a subtitle menu.

- [x] **T181.** Implement the playback speed indicator.

- [x] **T182.** Implement the fullscreen control.

- [x] **T183.** Implement the playback timeline.

- [x] **T184.** Implement elapsed and total playback time.

- [x] **T185.** Automatically hide unnecessary overlays during playback after an initial three-second inactivity timeout. Wake only for relevant input, frame updates or a scheduled timeout.

- [ ] **T186.** Ensure controls remain usable at small window sizes and with different display scaling factors.

## **Phase 14 — Playback controls**

- [x] **T187.** Implement a typed playback-state model covering empty, loading, playing, paused, ended and error states.

- [x] **T188.** Implement all playback commands through explicit Rust functions.

- [x] **T189.** Implement keyboard shortcuts.

- [x] **T190.** Implement integer-based playback speed control.

- [x] **T191.** Implement seek-request coalescing to avoid sending excessive commands while dragging the timeline.

- [x] **T192.** Implement end-of-file handling and reset the player to an appropriate idle state.

### **Keyboard shortcuts**

| Key         | Action                                          |
| ----------- | ----------------------------------------------- |
| `Ctrl + O`  | Open video                                      |
| `Space`     | Play / pause                                    |
| `Left`      | Seek backward 5 seconds                         |
| `Right`     | Seek forward 5 seconds                          |
| `Up`        | Increase volume                                 |
| `Down`      | Decrease volume                                 |
| `M`         | Mute                                            |
| `[`         | Decrease playback speed by 10 percentage points |
| `]`         | Increase playback speed by 10 percentage points |
| `Backspace` | Reset speed to 100%                             |
| `F`         | Fullscreen                                      |
| `Esc`       | Exit fullscreen or dismiss overlay              |
| `Ctrl + Q`  | Close application                               |

### **Exact playback speed behaviour**

Store playback speed as an integer percentage.

```
const MIN_SPEED: u16 = 10;
const MAX_SPEED: u16 = 300;
const DEFAULT_SPEED: u16 = 100;
const SPEED_STEP: u16 = 10;
```

When increasing speed:

```
speed = speed.saturating_add(SPEED_STEP).min(MAX_SPEED);
```

When decreasing speed:

```
speed = speed.saturating_sub(SPEED_STEP).max(MIN_SPEED);
```

Convert to floating point only when sending the value to MPV:

```
let mpv_speed = f64::from(speed) / 100.0;
```

Expected sequence:

```
100% → 110% → 120% → 130% → 140%
140% → 130% → 120% → 110% → 100%
```

Never repeatedly multiply the current speed by `1.1` or `0.9`.

Enable audio pitch correction by default.

## **Phase 15 — Subtitle implementation**

- [x] **T193.** Implement selection of supported embedded subtitle tracks.

- [x] **T194.** Display generic track identifiers and bounded language labels without unnecessary metadata.

- [x] **T195.** Implement external subtitle selection through the trusted launcher.

- [x] **T196.** Transfer external subtitles as read-only descriptors.

- [x] **T197.** Configure MPV and libass to render subtitles using trusted fonts.

- [x] **T198.** Implement subtitle disabling and switching without reloading the video.

- [ ] **T199.** Test subtitles during seeking, pausing, fullscreen and playback-speed changes.

### **Subtitle policy**

| Format           | External     | Embedded |
| ---------------- | ------------ | -------- |
| SRT              | Yes          | Yes      |
| ASS              | Yes          | Yes      |
| SSA              | Yes          | Yes      |
| PGS              | No initially | Optional |
| VobSub           | No initially | Optional |
| Remote subtitles | No           | No       |
| Embedded fonts   | No           | No       |

The launcher and worker transport enforce a 16 MiB size check on the external descriptor at handoff. The worker retains up to four external subtitle files per video. The menu examines up to 64 stream entries, exposes subtitle IDs and short language tags, and resets on each new video. Installed playback verification remains open.

Do not attempt to sanitise subtitle formats with custom parsers. Treat all subtitle content as untrusted and parse it only inside the restricted player.

## **Phase 16 — Performance optimisation**

- [ ] **T200.** Establish a reproducible baseline before changing performance settings.

- [ ] **T201.** Measure process startup time, first-frame latency, RAM, CPU usage, GPU activity, thread count and dropped frames.

- [ ] **T202.** Tune MPV buffering using measured playback workloads.

- [ ] **T203.** Remove unnecessary application threads, timers, allocations, repeated property queries and repaint requests.

- [ ] **T204.** Benchmark release compiler optimisation settings and retain the best measured configuration.

- [ ] **T205.** Test resource cleanup by repeatedly opening and closing videos and monitoring descriptors, processes, CPU memory and GPU memory.

The source audit removed duplicate render wake-ups, reused the paint callback,
bounded native event work per UI pass, suspended timeline observations while
controls are hidden, and deferred subtitle metadata queries until menu use.
Video loads now use asynchronous commands. Idle libmpv rendering resources
are explicitly released, and bilinear chroma sampling avoids a separate
full-resolution upscaling pass. The installed 8K and long-session measurements
are tracked in [BENCHMARKS.md](BENCHMARKS.md).

## **Phase 17 — Security verification**

- [ ] **T206.** Test both processes for unauthorised filesystem access, network access, D-Bus access and inherited descriptor leakage.

- [ ] **T207.** Test malformed media, malformed subtitles, invalid URIs, hostile IPC messages and unsupported containers.

- [ ] **T208.** Test malicious external references, embedded fonts, attachments, playlists, scripts and attempts to modify source files.

- [ ] **T209.** Test denial-of-service conditions, excessive dimensions, large track counts, memory pressure, worker crashes and stalled playback. Evaluate enforceable worker resource limits without breaking hardware decoding.

- [ ] **T210.** Audit every unsafe Rust block, FFI declaration, callback and descriptor ownership transition.

- [ ] **T211.** Audit Rust and native dependencies, resolved build features, licences, vulnerabilities and source integrity.

- [ ] **T212.** Repeat the security tests against the actual installed release Flatpak, not only development executables.

- [ ] **T213.** Document all residual risks and security limitations. Block release if a mandatory isolation property remains unverified.

## **Phase 18 — Final release**

- [ ] **T214.** Remove test executables, diagnostic utilities, development-only files and unnecessary build artifacts from the release package.

- [ ] **T215.** Build the optimised release entirely through the approved Flatpak build environment.

- [ ] **T216.** Inspect the final package's binaries, shared libraries, permissions, metadata and dependency inventory.

- [ ] **T217.** Run the complete test suite and performance regression suite.

- [ ] **T218.** Produce a software bill of materials, release notes and reproducible build instructions.

- [ ] **T219.** Install the release on a clean supported Linux environment and test real Intel hardware.

- [ ] **T220.** Release only after all mandatory functionality, security and performance gates have passed.

Current source checks cover package IDs, native archive pins, and consistency
between the Cargo lockfile and the Flatpak vendored crate sources. The final
package inventory, installed subtitle checks, security validation, memory and
seek benchmarks, and Intel graphics measurements still require a release
build. The [threat model](THREAT_MODEL.md) also records the open worker-lifecycle
requirement.
