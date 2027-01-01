# Dependency registry

This registry records the project’s Rust, runtime and bundled playback dependencies.

| Component | Starting version | Intended use and features | Upstream licence |
| --- | --- | --- | --- |
| [Rust standard library](https://doc.rust-lang.org/std/) | Toolchain version | Shared protocol and standard tools | MIT OR Apache-2.0 |
| [eframe / egui](https://github.com/emilk/egui) | 0.38.0 | Player UI with eframe defaults disabled and Wayland, Glow and default fonts requested | MIT OR Apache-2.0 |
| [glow](https://github.com/grovesNL/glow) | Resolved through eframe | Player OpenGL interface | MIT OR Apache-2.0 |
| [zbus](https://docs.rs/zbus/latest/zbus/) | 6.6.0 | Launcher portal client with minimal client features | MIT |
| [url](https://github.com/servo/rust-url) | 2.5.9 | Launcher file URI validation with minimal features | MIT OR Apache-2.0 |
| [rustix](https://github.com/bytecodealliance/rustix) | 1.1.6 | Linux file descriptors and system calls | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| [Landlock](https://landlock.io/) | 0.4.8 | Worker file write and truncate confinement | MIT OR Apache-2.0 |
| [Freedesktop SDK](https://freedesktop-sdk.gitlab.io/documentation/) | 26.08 | Flatpak SDK and platform libraries | Per component |
| [libmpv](https://github.com/mpv-player/mpv/blob/master/Copyright) | 0.42.0 | Player client and OpenGL rendering APIs | GPL-2.0-or-later by default |
| [FFmpeg](https://ffmpeg.org/legal.html) | 9.1 | Required local demuxers and decoders | LGPL-2.1-or-later by default, build-dependent |
| [libass](https://github.com/libass/libass) | 0.17.5 | Subtitle rendering | ISC |
| [libplacebo](https://github.com/haasn/libplacebo) | 7.387.0 | Video processing | LGPL-2.1-or-later |
| [libva](https://github.com/intel/libva) | Runtime-compatible | VA-API | MIT |
| [Intel Media Driver](https://github.com/intel/media-driver), [Mesa](https://mesa3d.org/) and [EGL](https://www.khronos.org/egl/) | Runtime graphics stack | Intel decoding and graphics | Per component |
| [Wayland](https://wayland.freedesktop.org/) and [PulseAudio](https://www.freedesktop.org/wiki/Software/PulseAudio/) | Runtime-compatible | Display and audio | MIT and LGPL-2.1-or-later client libraries, respectively |
| [FreeType](https://freetype.org/), [HarfBuzz](https://github.com/harfbuzz/harfbuzz) and [Fontconfig](https://www.freedesktop.org/wiki/Software/fontconfig/) | Runtime-compatible | Fonts and text shaping | FreeType License OR GPL-2.0-or-later, HarfBuzz MIT-style, Fontconfig MIT-style |

Prefer maintained runtime libraries. Record the resolved versions, build options and licence notices before distributing binaries.

## Stable dependency refresh on 1 January 2027

The new exact direct pins are eframe 0.38.1, zbus 6.12.0, zruntime
0.3.1, rustix 1.1.7, libc 0.2.192, url 2.5.9, landlock 0.4.8 and
raw-window-handle 0.6.2. Rust 1.101.0 is pinned in both the toolchain
file and Flatpak build, with archive hashes from the official Rust release
manifest. The registry resolver generated the lockfile and the launcher
and protocol targets compiled in [GitHub Actions](https://github.com/secure-code-jpg/Video-player-rust/actions/runs/53150738313).
The build generates vendored source entries and checksums for all 331
locked registry packages from Cargo.lock. Native playback dependencies and the runtime branch remain unchanged.
A full installed playback and current advisory review are separate from this
dependency refresh.

The following earlier inventories record their original review results, not
the updated dependency graph.

## Stable release review on 11 December 2026

All seven direct Rust pins matched crates.io's latest stable versions. The
pinned Rust 1.100.1 toolchain matched the stable channel. Cargo updated the
compatible build dependencies `cc` to 1.14.0 and `find-msvc-tools` to 0.1.18
in the lockfile and the Flatpak source list. Cargo Deny 0.22.3 reported
`advisories ok` for the locked x86-64 graph with all workspace features
enabled against RustSec database revision `9af89d8`.

The native pins also matched the latest stable releases checked. The versions
were libmpv 0.42.0, FFmpeg 9.1, libass 0.17.5, libplacebo 7.387.0, hwdata
0.414 and libdisplay-info 0.4.0. Glad, Jinja and MarkupSafe use the exact
submodule revisions of the libplacebo release. Runtime libraries are selected
by Freedesktop SDK 26.08, whose latest published source tag checked was 26.08.6.
That tag's libva recipe enables Wayland and exports the development library
needed by libmpv's Wayland VA-API backend.

This review covers RustSec advisories in the resolved Rust graph. The native
and runtime advisory review and installed binary inventory remain open.

The manifest requires Flatpak 1.18.6 on the 1.18 series and 1.19.4 on the 1.19
series to select the releases with patched Spawn portal handling.
[Flatpak Spawn advisory](https://github.com/flatpak/flatpak/security/advisories/GHSA-5jrj-948r-2wx6)

On 11 December 2026 the direct Rust pins matched the latest stable releases
and the stable Rust channel still supplied 1.100.1. Cargo updated the
transitive color-processing crates `moxcms` to 0.8.2 and `pxfm` to 0.2.1.
The locked x86-64 graph passed Cargo Deny against RustSec revision `9af89d8`.
The Linux dependency tree includes Wayland and Glow with X11 and WGPU
absent. libplacebo's optional OpenGL loader and FFmpeg's pipe protocol are
disabled. Installed playback validation for these changes is pending.

## Freedesktop SDK 26.08 native inventory

On 10 December 2026, upstream listed MPV 0.42.0 and FFmpeg 9.1 as the latest stable releases. The MPV release requires libass, libplacebo and six FFmpeg libraries. The packaged build passed the client ABI check with FFmpeg 9.1. [MPV release](https://github.com/mpv-player/mpv/releases/tag/v0.42.0) · [MPV Meson dependencies](https://github.com/mpv-player/mpv/blob/v0.42.0/meson.build) · [FFmpeg releases](https://ffmpeg.org/download.html)

The x86-64 SDK commit `70c90e913d4355dc4295e354e5ea9e163317782fbbf9795ece52f96079637dce` reported the following `pkg-config` versions. [Installed SDK inventory](https://github.com/secure-code-jpg/Video-player-rust/actions/runs/48568283075)

| Module | Version |
| --- | --- |
| libavcodec | 62.28.104 |
| libavfilter | 11.14.104 |
| libavformat | 62.12.104 |
| libavutil | 60.26.104 |
| libass, libplacebo | Unavailable |
| libva | 1.24.0 |
| egl, gl | 26.3.1 |
| wayland-client | 1.26.0 |
| wayland-protocols | 1.50 |
| libpulse | 17.0-dirty |

The Freedesktop SDK 26.08.6 source pins FFmpeg 8.1.4 and explicitly disables H.264 and HEVC decoders in its base build. The app builds FFmpeg with its own H.264 and HEVC decoders. [FFmpeg source pin](https://gitlab.com/freedesktop-sdk/freedesktop-sdk/-/blob/c5c56bafc5ffd18a979e91622533d0b6bc1b9406/elements/include/ffmpeg.yml) · [SDK codec configuration](https://gitlab.com/freedesktop-sdk/freedesktop-sdk/-/blob/c5c56bafc5ffd18a979e91622533d0b6bc1b9406/elements/components/ffmpeg.bst)

## Bundled native playback libraries

The Flatpak manifest pins MPV 0.42.0, FFmpeg 9.1, libass 0.17.5, libplacebo 7.387.0 and libdisplay-info 0.4.0 by SHA-256. The build pins the OpenGL code generator and its Python dependencies to the commits selected by libplacebo. hwdata 0.414 supplies the PNP identification database when compiling libdisplay-info and is removed from the installed application. [Flatpak manifest](flatpak/io.github.secure_code_jpg.VideoPlayer.json)

The resolved build provides the libmpv shared library with OpenGL, EGL, Wayland, DRM, VA-API and PulseAudio enabled. The standalone MPV executable and optional Lua, JavaScript, C plugins, archive, disc, capture, X11, Vulkan and unused audio backends are disabled. Direct DRM support uses libdisplay-info. FFmpeg disables networking, input devices, encoders, muxers and command-line programs. It enables only the local file and file descriptor protocols. The decoder and demuxer allowlists are recorded in Phase 10.

The supplied 0.4 beta bundle's ELF entries resolve into these groups. The
process map on Secureblue also showed runtime-provided driver dependencies.

| Bundled component | Relevant direct library dependencies |
| --- | --- |
| Launcher | C runtime and compiler support |
| Player worker | libmpv, EGL and standard runtime libraries |
| libmpv | FFmpeg, libass, libplacebo, PulseAudio, Wayland, EGL, xkbcommon, DRM, libdisplay-info and VA-API |
| FFmpeg | Other FFmpeg libraries, dav1d, libva and libva-drm |
| libass | FreeType, HarfBuzz, Fontconfig and FriBidi |
| libplacebo | C and C++ runtime and compiler support |

X11 and GLX libraries in the supplied map are under the Freedesktop
runtime or its GL extension. The app's ELF entries omit direct links to
X11, GLX and libva-x11. The updated build disables libmpv's standalone
Wayland EGL output and keeps the OpenGL render API, Wayland VA-API and
DRM dependencies used for playback. [Build feature definitions](https://github.com/mpv-player/mpv/blob/v0.42.0/meson.build)

The verification run loaded the packaged libass, libplacebo, libdisplay-info and all six FFmpeg libraries from `/app/lib`. Their FFmpeg library versions are 63.24.100 (avcodec), 12.8.100 (avfilter), 63.16.100 (avformat), 61.19.100 (avutil), 7.6.100 (swresample) and 10.5.100 (swscale). The libmpv client ABI probe passed. All ten bundled shared libraries had GNU_RELRO, immediate symbol binding and nonexecutable stacks. [Native build verification](https://github.com/secure-code-jpg/Video-player-rust/actions/runs/48574310256)

The reduced FFmpeg build includes MOV, Matroska, ASS, SRT, AAC, MP3 and FLAC demuxers, and H.264, HEVC, AV1, AAC, MP3, Opus, FLAC, AC-3, SubRip and ASS-family decoders. The SDK supplies dav1d for software AV1. The enabled hardware accelerators are H.264, HEVC, and AV1 VA-API. FFmpeg enables `aformat`, `aresample`, `atempo`, `format` and `scale` alongside its graph input and output filters. The earlier installed audio and video codec matrix passed in MP4 and MKV. The restored H.264 path is pending installed validation. [Reduced build and codec verification](https://github.com/secure-code-jpg/Video-player-rust/actions/runs/48627926200)

## Verified Rust dependency resolution

The launcher pins `zbus` 6.6.0 with `default-rt` and `proxy`, `url` 2.5.9 with `std`, and `rustix` 1.1.6 with `fs` and `std`. All disable default features. The zbus runtime enables Unix and TCP transport support upstream. The launcher must use the Unix session bus, and the Flatpak must deny runtime network access. The launcher uses the already resolved `zruntime` 0.2.4 directly with its `runtime` and `helper` features to enforce startup and shutdown deadlines on the same runtime as zbus. This adds no crate to the resolved dependency set.

The player pins `landlock` 0.4.8 to apply filesystem mutation restrictions before Ready. It uses the already resolved `libc` 0.2.191 to apply checked Linux resource limits and release free glibc pages after playback. The player also pins `eframe` 0.38.0 with `wayland`, `glow`, and `default_fonts` and disables defaults. The protocol crate uses the standard library and the existing rustix 1.1.6 crate with `fs`, `net`, and `std` enabled. Rustix creates the unnamed Unix sequenced-packet sockets and validates the type and access mode of received descriptors.

[Cargo.lock](Cargo.lock) records all 336 resolved packages and registry checksums. The lockfile includes optional and cross-platform packages. The Linux feature tree and compiler artifacts showed no active clipboard, browser-link, X11, WGPU or ashpd dependencies. The duplicate report identified upstream requirements for different `rustix`, `thiserror` and `thiserror-impl` versions. Their upstream version constraints govern resolution.

Cargo Audit checked the pre-Landlock lockfile against the RustSec database on 10 December 2026 and exited successfully. [Dependency validation run](https://github.com/secure-code-jpg/Video-player-rust/actions/runs/48511324246)

RustSec lists an advisory for enumflags2 releases before 0.7.7. The lockfile uses 0.7.12. The advisory inventory at b6bd079 lists no entries for Landlock or enumflags2_derive. [RustSec advisory](https://rustsec.org/advisories/RUSTSEC-2023-0035.html)

### Linux build inventory

The verification run recorded the following package versions and licences from Cargo metadata for the active build. Native dependencies will be inventoried once the Flatpak packages are selected.

| Package | Version | Licence |
| --- | --- | --- |
| accesskit | 0.25.2 | MIT OR Apache-2.0 |
| adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 |
| ahash | 0.8.17 | MIT OR Apache-2.0 |
| arrayvec | 0.7.9 | MIT OR Apache-2.0 |
| async-trait | 0.1.92 | MIT OR Apache-2.0 |
| autocfg | 1.5.1 | Apache-2.0 OR MIT |
| bitflags | 2.13.2 | MIT OR Apache-2.0 |
| bytemuck | 1.25.2 | Zlib OR Apache-2.0 OR MIT |
| bytemuck_derive | 1.12.1 | Zlib OR Apache-2.0 OR MIT |
| byteorder-lite | 0.1.0 | Unlicense OR MIT |
| calloop | 0.13.0 | MIT |
| calloop-wayland-source | 0.3.0 | MIT |
| cc | 1.13.0 | MIT OR Apache-2.0 |
| cfg_aliases | 0.2.2 | MIT |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 |
| color | 0.3.3 | Apache-2.0 OR MIT |
| crc32fast | 1.5.6 | MIT OR Apache-2.0 |
| cursor-icon | 1.2.0 | MIT OR Apache-2.0 OR Zlib |
| displaydoc | 0.2.7 | MIT OR Apache-2.0 |
| dlib | 0.5.3 | MIT |
| document-features | 0.2.12 | MIT OR Apache-2.0 |
| downcast-rs | 1.2.1 | MIT/Apache-2.0 |
| dpi | 0.1.2 | Apache-2.0 AND MIT |
| ecolor | 0.38.0 | MIT OR Apache-2.0 |
| eframe | 0.38.0 | MIT OR Apache-2.0 |
| egui | 0.38.0 | MIT OR Apache-2.0 |
| egui_glow | 0.38.0 | MIT OR Apache-2.0 |
| egui-winit | 0.38.0 | MIT OR Apache-2.0 |
| either | 1.19.0 | MIT OR Apache-2.0 |
| emath | 0.38.0 | MIT OR Apache-2.0 |
| endi | 1.1.1 | MIT |
| enumflags2 | 0.7.12 | MIT OR Apache-2.0 |
| enumflags2_derive | 0.7.12 | MIT OR Apache-2.0 |
| epaint | 0.38.0 | MIT OR Apache-2.0 |
| epaint_default_fonts | 0.38.0 | (MIT OR Apache-2.0) AND OFL-1.1 AND Ubuntu-font-1.0 |
| euclid | 0.22.14 | MIT OR Apache-2.0 |
| fdeflate | 0.3.7 | MIT OR Apache-2.0 |
| fearless_simd | 1.3.0 | Apache-2.0 OR MIT |
| fearless_simd_macros | 0.1.0 | Apache-2.0 OR MIT |
| find-msvc-tools | 0.1.17 | MIT OR Apache-2.0 |
| flate2 | 1.1.11 | MIT OR Apache-2.0 |
| foldhash | 0.1.5 | Zlib |
| foldhash | 0.2.0 | Zlib |
| font-types | 0.12.7 | MIT OR Apache-2.0 |
| form_urlencoded | 1.2.3 | MIT OR Apache-2.0 |
| futures-core | 0.3.34 | MIT OR Apache-2.0 |
| futures-io | 0.3.34 | MIT OR Apache-2.0 |
| getrandom | 0.4.4 | MIT OR Apache-2.0 |
| gl_generator | 0.14.0 | Apache-2.0 |
| glow | 0.17.0 | MIT OR Apache-2.0 OR Zlib |
| glutin | 0.32.3 | Apache-2.0 |
| glutin_egl_sys | 0.7.1 | Apache-2.0 |
| glutin-winit | 0.5.0 | MIT |
| guillotiere | 0.7.0 | MIT/Apache-2.0 |
| harfrust | 0.15.0 | MIT |
| hashbrown | 0.15.5 | MIT OR Apache-2.0 |
| hashbrown | 0.17.2 | MIT OR Apache-2.0 |
| hex | 0.4.3 | MIT OR Apache-2.0 |
| icu_collections | 2.4.0 | Unicode-3.0 |
| icu_locale_core | 2.4.0 | Unicode-3.0 |
| icu_normalizer | 2.4.0 | Unicode-3.0 |
| icu_normalizer_data | 2.4.0 | Unicode-3.0 |
| icu_properties | 2.4.0 | Unicode-3.0 |
| icu_properties_data | 2.4.0 | Unicode-3.0 |
| icu_provider | 2.4.0 | Unicode-3.0 |
| idna | 1.1.0 | MIT OR Apache-2.0 |
| idna_adapter | 1.2.2 | Apache-2.0 OR MIT |
| image | 0.25.10 | MIT OR Apache-2.0 |
| itertools | 0.15.0 | MIT OR Apache-2.0 |
| khronos_api | 3.1.0 | Apache-2.0 |
| kurbo | 0.13.1 | Apache-2.0 OR MIT |
| launcher | 0.1.0 | AGPL-3.0-or-later |
| landlock | 0.4.8 | MIT OR Apache-2.0 |
| libc | 0.2.191 | MIT OR Apache-2.0 |
| libloading | 0.8.9 | ISC |
| linebender_resource_handle | 0.1.1 | Apache-2.0 OR MIT |
| linux-raw-sys | 0.12.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| linux-raw-sys | 0.4.15 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| litemap | 0.8.3 | Unicode-3.0 |
| litrs | 1.1.0 | MIT OR Apache-2.0 |
| lock_api | 0.4.14 | MIT OR Apache-2.0 |
| log | 0.4.35 | MIT OR Apache-2.0 |
| memchr | 2.8.4 | Unlicense OR MIT |
| memmap2 | 0.9.12 | MIT OR Apache-2.0 |
| miniz_oxide | 0.8.9 | MIT OR Zlib OR Apache-2.0 |
| miniz_oxide | 0.9.1 | MIT OR Zlib OR Apache-2.0 |
| moxcms | 0.8.2 | BSD-3-Clause OR Apache-2.0 |
| nohash-hasher | 0.2.0 | Apache-2.0 OR MIT |
| num-traits | 0.2.19 | MIT OR Apache-2.0 |
| once_cell | 1.21.4 | MIT OR Apache-2.0 |
| ordered-stream | 0.2.0 | MIT OR Apache-2.0 |
| parking_lot | 0.12.5 | MIT OR Apache-2.0 |
| parking_lot_core | 0.9.12 | MIT OR Apache-2.0 |
| peniko | 0.6.1 | Apache-2.0 OR MIT |
| percent-encoding | 2.3.2 | MIT OR Apache-2.0 |
| pin-project-lite | 0.2.19 | Apache-2.0 OR MIT |
| pkg-config | 0.3.34 | MIT OR Apache-2.0 |
| player | 0.1.0 | AGPL-3.0-or-later |
| png | 0.18.1 | MIT OR Apache-2.0 |
| polling | 3.12.0 | Apache-2.0 OR MIT |
| polycool | 0.4.0 | MIT OR Apache-2.0 |
| potential_utf | 0.1.6 | Unicode-3.0 |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 |
| profiling | 1.0.18 | MIT OR Apache-2.0 |
| protocol | 0.1.0 | AGPL-3.0-or-later |
| pxfm | 0.2.1 | BSD-3-Clause OR Apache-2.0 |
| quick-xml | 0.41.0 | MIT |
| quote | 1.0.47 | MIT OR Apache-2.0 |
| raw-window-handle | 0.6.2 | MIT OR Apache-2.0 OR Zlib |
| read-fonts | 0.46.0 | MIT OR Apache-2.0 |
| rustix | 0.38.44 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| rustix | 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| scoped-tls | 1.0.1 | MIT/Apache-2.0 |
| scopeguard | 1.2.0 | MIT OR Apache-2.0 |
| self_cell | 1.3.0 | Apache-2.0 OR GPL-2.0-only |
| serde | 1.0.230 | MIT OR Apache-2.0 |
| serde_core | 1.0.230 | MIT OR Apache-2.0 |
| serde_derive | 1.0.230 | MIT OR Apache-2.0 |
| serde_repr | 0.1.21 | MIT OR Apache-2.0 |
| shlex | 2.0.1 | MIT OR Apache-2.0 |
| simd-adler32 | 0.3.10 | MIT |
| skrifa | 0.49.0 | MIT OR Apache-2.0 |
| slab | 0.4.12 | MIT |
| smallvec | 1.16.6 | MIT OR Apache-2.0 |
| smithay-client-toolkit | 0.19.2 | MIT |
| smol_str | 0.2.2 | MIT OR Apache-2.0 |
| socket2 | 0.6.5 | MIT OR Apache-2.0 |
| stable_deref_trait | 1.2.1 | MIT OR Apache-2.0 |
| static_assertions | 1.1.0 | MIT OR Apache-2.0 |
| syn | 2.0.119 | MIT OR Apache-2.0 |
| syn | 3.0.10 | MIT OR Apache-2.0 |
| synstructure | 0.14.0 | MIT |
| thiserror | 1.0.69 | MIT OR Apache-2.0 |
| thiserror | 2.0.21 | MIT OR Apache-2.0 |
| thiserror-impl | 1.0.69 | MIT OR Apache-2.0 |
| thiserror-impl | 2.0.21 | MIT OR Apache-2.0 |
| tinystr | 0.8.5 | Unicode-3.0 |
| tracing | 0.1.44 | MIT |
| tracing-core | 0.1.36 | MIT |
| unicode-general-category | 1.1.0 | Apache-2.0 |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| unicode-properties | 0.1.5 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| unicode-segmentation | 1.14.0 | MIT OR Apache-2.0 |
| url | 2.5.9 | MIT OR Apache-2.0 |
| utf_types | 1.0.0 | Apache-2.0 OR MIT |
| utf8_iter | 1.1.0 | Apache-2.0 OR MIT |
| uuid | 1.29.3 | Apache-2.0 OR MIT |
| vello_common | 0.4.0 | Apache-2.0 OR MIT |
| vello_cpu | 0.4.0 | Apache-2.0 OR MIT |
| version_check | 0.9.5 | MIT/Apache-2.0 |
| wayland-backend | 0.3.17 | MIT |
| wayland-client | 0.31.15 | MIT |
| wayland-csd-frame | 0.3.0 | MIT |
| wayland-cursor | 0.31.14 | MIT |
| wayland-protocols | 0.32.13 | MIT |
| wayland-protocols-plasma | 0.3.12 | MIT |
| wayland-protocols-wlr | 0.3.12 | MIT |
| wayland-scanner | 0.31.11 | MIT |
| wayland-sys | 0.31.11 | MIT |
| web-time | 1.1.0 | MIT OR Apache-2.0 |
| winit | 0.30.13 | Apache-2.0 |
| winnow | 1.0.5 | MIT |
| writeable | 0.6.4 | Unicode-3.0 |
| xcursor | 0.3.12 | MIT |
| xkbcommon-dl | 0.4.2 | MIT |
| xkeysym | 0.2.1 | MIT OR Apache-2.0 OR Zlib |
| xml-rs | 0.8.29 | MIT |
| yoke | 0.8.4 | Unicode-3.0 |
| yoke-derive | 0.8.4 | Unicode-3.0 |
| zbus | 6.6.0 | MIT |
| zbus_macros | 6.6.0 | MIT |
| zbus_utils | 6.2.0 | MIT |
| zcheapstr | 1.4.0 | MIT |
| zerocopy | 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT |
| zerofrom | 0.1.8 | Unicode-3.0 |
| zerofrom-derive | 0.1.8 | Unicode-3.0 |
| zerotrie | 0.2.5 | Unicode-3.0 |
| zerovec | 0.11.9 | Unicode-3.0 |
| zerovec-derive | 0.11.7 | Unicode-3.0 |
| zruntime | 0.2.4 | MIT |
