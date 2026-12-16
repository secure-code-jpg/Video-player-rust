# Installed security verification for a2e65ab

**Release status — open.** The installed worker passed the descriptor lifetime
and recovery checks. Isolation probes confirmed the file, network and bus
restrictions tested below. The nested sandbox could record from a
synthetic PulseAudio monitor. The release checks on an Intel desktop and the
remaining [Phase 17 tests](../TASKS.md#phase-17--security-verification) are still open.

The build and installed tests ran on 13 December 2026. The inventory, startup
refusal and advisory checks were rechecked on 16 December. Results apply to
this x86-64 bundle and runtime combination.

## Tested build

| Item | Recorded value |
| --- | --- |
| Reviewed source | [`a2e65ab7eaff7f3185cb8f5ab2f859f37aa08a515b4e1a347040c8c90fe2de03`](https://github.com/secure-code-jpg/Video-player-rust/commit/a2e65ab7eaff7f3185cb8f5ab2f859f37aa08a515b4e1a347040c8c90fe2de03) |
| Release build | [Build Flatpak 49118999332](https://github.com/secure-code-jpg/Video-player-rust/actions/runs/49118999332), Rust 1.100.1, locked offline release build |
| Artifact ZIP | ID `16678039955`, SHA-256 `e87c22328d12e2ef2d9181c11ecdca18289c520fb8c8515d5a4dbcdb014dfd68` |
| Bundle SHA-256 | `e79d37c80130f32fc76af347e95236a6a99af0e7736e24cdf032ce25da418b70` |
| Installed app | `io.github.secure_code_jpg.VideoPlayer/x86_64/master`, OSTree commit `7370465ff9514625b87dc720b27034545e9f3a60ef9e822340566a94c8d75a98` |
| Freedesktop Platform 26.08 | `55c0997eecae4eeeb6701b6f95c830388eee17280bb4d9e48f5e50368200188b` |
| Freedesktop GL.default 26.08 | `6e13eeacd3ed93efc87c7650b7eceae608b0cf9b755508f93fa855604c0e50f1` |
| Sandbox | Flatpak 1.18.6, Spawn portal version 8, supports mask 1 |
| Successful startup | [Verification run 49120003840](https://github.com/secure-code-jpg/Video-player-rust/actions/runs/49120003840), Ubuntu 24.04, Linux 7.0.0-1020-azure, headless Weston |
| Refused startup | Private Debian 13 session on Linux 6.18.64, Landlock ABI query returned `ENOSYS` |

The [verification workflow and fixtures](https://github.com/secure-code-jpg/Video-player-rust/tree/9dd28a37a2d99d8651105847c072b313e8ceb3453d56849e31cd6099cd0e318a)
ran on a dedicated branch. The workflow checked both digests before installing
the original bundle. The Rust write probe ran in a separate `policy` installation
after the release tests. It used the reviewed `confinement.rs` and matching
Flatpak permissions. No test code was added to the release.

## Test results

| Result | Boundary | Observation |
| --- | --- | --- |
| Passed | Build and installation | GitHub built the reviewed commit. The local and hosted installations reported the same app and Platform commits. |
| Passed | Effective permissions | The manifest, installed metadata, `flatpak info --show-permissions` and running sandbox context agreed on Wayland, PulseAudio and DRI only. No network share, X11 socket, host filesystem grant or broad bus grant appeared. |
| Passed | Filesystem | The host read two disposable files in its private home and work directory. Both paths were inaccessible from the outer app and nested sandbox probes. |
| Passed | Networking | The host connected to a private IPv4 loopback listener. Both probes had distinct network namespaces, empty IPv4 route tables and refused connections to that listener. |
| Passed | D-Bus | A private test service answered host pings on both test buses. Neither sandbox could reach it. The outer app could query the Spawn portal through its filtered bus. The nested probe could connect to neither bus nor query the portal. |
| Passed | Missing confinement | On three runs the installed worker sent `WorkerError` first, closed the control socket and exited 1. It never sent `Ready`. Three full launcher runs surfaced the Landlock error and exited 1. |
| Passed | Startup with confinement | All three release worker sessions reached `Ready` with `NoNewPrivs=1` and both `RLIMIT_DATA` limits at 2,147,483,648 bytes. Startup requires full Landlock enforcement before window creation. |
| Passed | Write policy fixture | Before policy application, a writable reopen of the disposable read-only descriptor succeeded. Afterward the read still worked, the writable reopen through `/proc/self/fd/0` failed, and scratch-file truncation, creation and deletion returned permission denied. Opening `/dev/null` for writing still worked. |
| Passed | Installed descriptor lifecycle | Three sessions sent H.264 MP4, SRT and MP3 descriptors over a sequenced-packet socket. All observed media descriptors were read-only and close-on-exec. After video replacement only the new MP4 remained. Fixture hashes stayed unchanged. |
| Passed | Failed load and reuse | In each session a malformed MP4 left no fixture descriptors open. The same worker PID then retained a valid MP4 again. Each session ended with an explicit shutdown, exit 0 and no remaining player process. |
| Passed | Supervised worker crashes | Three fresh launcher sessions each lost their own worker to a deliberate SIGKILL after startup. The launcher reported worker status 137, exited 1 and left no player running. Subsequent launches started new workers. Recovery requires relaunch. |
| **Failed** | Playback-only audio assumption | The outer and nested probes each read 512 bytes of silence from `fixture.monitor` on a private PulseAudio null sink. The socket permits capture in this setup. No physical device or user audio was accessed. |
| Passed | Rust checks | Formatting and workspace Clippy with warnings denied passed. All 47 tests passed, including private D-Bus tests, descriptor rejection, close-on-exec, packet bounds and both replacement reply orderings. |
| Untested | Hardware-specific restrictions | The hosts had no Intel render node. DRM write and ioctl exceptions, denial of unrelated device ioctls, and VA-API playback with this exact bundle remain open. |
| Untested | Other write operations and failures | Rename, hard-link and individual resource-limit syscall failures were reviewed in source only. The installed negative test exercised missing Landlock. |
| Untested | Desktop integration | The media cycles supplied controlled descriptors directly. The desktop FileChooser, mounted document grant, actual recording policy and crash during a live chooser were outside these runs. |

The effective context was checked inside each running sandbox. The private
user installation had no override files. A separate system override query
was unavailable because the host had no system bus.

The local isolation probes used runtime commands in the installed app and
`flatpak-spawn` with the [launcher's flags](../crates/launcher/src/sandbox.rs).
The nested session reported `sandbox=true`, network unsharing and only the
three intended grants. These probes measured what the sandbox permits.
They did not run the player’s Landlock code. The write fixture tested that
additional layer independently.

The hosted sessions sent descriptors to the unmodified installed player via
the same nested sandbox flags and inspected its file descriptors in `/proc`.
They measured retention and cleanup, without checking pixels or listening
to playback. The separate crash tests used the unmodified launcher. Mesa
reported unavailable hardware and Fontconfig reported unwritable caches.
No extra permissions were granted to silence either diagnostic.

## Native interface and lifetime review

| Result | Check | Evidence |
| --- | --- | --- |
| Passed | C declarations | Reviewed all 17 libmpv imports, the EGL context query and callback signatures in [ffi.rs](../crates/player/src/mpv/ffi.rs). C prototype checks compiled against the [0.42.0 headers](https://github.com/mpv-player/mpv/tree/v0.42.0/include/mpv) and EGL headers. The installed client reported API 2.6. |
| Passed | Data layout | C and Rust agreed on size, alignment and every field offset for the six shared structures. The event, property, end-file, render parameter, OpenGL initialization and framebuffer structures measured 24, 24, 32, 16, 16 and 16 bytes respectively. All 28 checked constants matched. |
| Passed | Other native calls | Checked the libc 0.2.191 bindings and C prototypes for `getrlimit`, `setrlimit` and `malloc_trim`. Reviewed the two limit calls, allocator trim and GL state changes against their preconditions. |
| Passed | Event ownership | One consumer polls with zero timeout. It reads typed replies while the event is live and copies retained values before the next poll. Async commands have a null terminator. The pinned implementation parses their argument vectors before returning. |
| Passed | Callback and descriptor ordering | The source review and three traced normal exits agreed on the order below. The instrumented fixture used software rendering and null audio, with synthetic files only. |
| Untested | Lost EGL context | The abnormal branch invalidates the renderer pointer and leaves native objects and descriptors alive until process exit. Context loss was not forced. |

The ABI checks target Linux x86-64. Rust uses a 32-bit signed slot for
`mpv_format` and passes only documented nonnegative values. The Rust command
vector is read-only through both pointer levels. The C declaration uses
`const char **` and the pinned implementation only reads the supplied vector.

On normal teardown the owner thread clears the paint target, checks the
original EGL context, removes the render update callback and frees the
renderer. It then removes the client wakeup callback, terminates and joins
the core, and releases the target and remaining media descriptors.
[Render updates](https://github.com/mpv-player/mpv/blob/v0.42.0/video/out/vo_libmpv.c#L230-L240)
and [client wakeups](https://github.com/mpv-player/mpv/blob/v0.42.0/player/client.c#L377-L385)
synchronize removal with callback invocation. During replacement,
[demuxer teardown precedes END_FILE](https://github.com/mpv-player/mpv/blob/v0.42.0/player/loadfile.c#L2144-L2200).

## Installed native inventory

**Passed.** The installed manifest matched the source checksums and options
for all six native build modules. The installed linker resolved all ten bundled
libraries from `/app/lib`. Both executables and all ten bundled libraries
had GNU RELRO, immediate binding and nonexecutable stacks. The
[SHA-256 list](installed-native-a2e65ab.sha256) covers both executables and
48 unique resolved dependencies, including the loader. It excludes drivers
and modules loaded later at runtime.

| Source | Versions |
| --- | --- |
| Application | libmpv 0.42.0, libass 0.17.5, libplacebo 7.387.0, libdisplay-info 0.4.0 |
| Application FFmpeg 9.1 | libavcodec 63.24.100, libavformat 63.16.100, libavfilter 12.8.100, libavutil 61.19.100, libswresample 7.6.100, libswscale 10.5.100 |
| Runtime graphics and media | dav1d 1.5.4, libva 2.24.1, libdrm 2.4.134, GLVND 1.7.0, Wayland 1.26.0, xkbcommon 1.13.2, PulseAudio client 17.0 |
| Runtime text | FreeType 2.15.0, Fontconfig 2.18.4, HarfBuzz 14.3.1, FriBidi 1.0.18, Graphite2 1.3.15 |
| Runtime audio dependencies | libsndfile 1.2.2, Ogg 1.3.6, Vorbis 1.3.7, FLAC 1.5.0, Opus 1.6.1 |
| Other runtime dependencies | glibc 2.44, GCC runtime 16.2.0, GLib 2.88.3, libffi 3.8.2, PCRE2 10.49, Expat 2.8.5, libpng 1.6.59, Brotli 1.2.1, bzip2 1.0.8, zlib-ng 2.3.3 |

Versions come from installed library APIs, resolved ELF files and the
installed manifests. The Platform also contains FFmpeg 8.1.4. The player's
linker resolution and libmpv version query both identified the app's 9.1 build.

To compare the same deployment in a disposable user installation, run from
the repository root with the reviewed bundle installed. A runtime update can
change the results independently of an app update.

```sh
app=io.github.secure_code_jpg.VideoPlayer//master
flatpak info --user --show-commit "$app"
flatpak info --user --show-permissions "$app"
flatpak info --user --show-commit org.freedesktop.Platform//26.08
flatpak info --user --show-commit org.freedesktop.Platform.GL.default//26.08
flatpak run --user --command=sha256sum "$app" --check - < docs/installed-native-a2e65ab.sha256
```

### FFmpeg and advisory coverage

**Passed for the enumerated components.** The source archive matched SHA-256
`1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433`.
The installed build reported networking disabled. Library iteration returned
the following registrations.

| Registry | Observed |
| --- | --- |
| Protocols | `fd` and `file` for input and output. Filesystem enforcement still matters. |
| Demuxers | AAC, ASS, FLAC, Matroska/WebM, MOV/MP4/M4A/3GP/3G2/MJ2, MP3, SRT |
| Decoders | h264, hevc, av1, libdav1d, aac, ac3, flac, mp3, mp3float, opus, ass, subrip |
| Parsers | AAC, AC-3/E-AC-3, AV1, FLAC, H.264, HEVC, MPEG audio, Opus |
| Hardware configurations | VA-API registered for H.264, HEVC and AV1 |
| Filters | aformat, aresample, atempo, format, scale, abuffer, abuffersink, buffer, buffersink |
| Other | No muxers or encoders. The separate bitstream filter registry still contained 56 entries. Registration alone does not establish use during playback. |

**Passed for the published fixes checked.** On 16 December 2026 the
[upstream security page](https://ffmpeg.org/security.html) had no dedicated
9.1 section. For the 11 distinct CVEs in its git master and 9.0 sections,
the following upstream fix commits were ancestors of
[`n9.1`](https://github.com/FFmpeg/FFmpeg/commit/74e4393595cf2b5857f0da925c4e0dd74ea306e5).
For entries with separate branch fixes, the table lists the ancestor of 9.1.

| Advisory | Matching commit prefixes |
| --- | --- |
| CVE-2025-59733 | `0469d68acb52` |
| CVE-2025-59734 | `d311382c38df`, `c41a70b6bb79` |
| CVE-2025-63757 | `0c6b7f9483a3` |
| CVE-2026-8461 | `c23d4da3128c`, `5806e8b9f34f`, `374b726ffa87` |
| CVE-2026-12706 | `2f60af465ad7` |
| CVE-2026-30997 | `1a2c16fe514b` |
| CVE-2026-30998 | `18b83f2d0a0f` |
| CVE-2026-30999 | `144af8f81abc` |
| CVE-2026-66038 | `e7cbfd1c507b` |
| CVE-2026-70629 | `cd1f545cf27b` |
| CVE-2026-70631 | `2f234ea34c81` |

**Passed.** Cargo Deny 0.22.3 reported `advisories ok` for the locked Rust
dependencies at RustSec revisions `9af89d8` and `6ec1da0`.

**Untested.** Commit ancestry cannot establish coverage of unlisted advisories,
later regressions or all native runtime components. Repeat the inventory and
advisory review for the release candidate after any runtime or source change.
