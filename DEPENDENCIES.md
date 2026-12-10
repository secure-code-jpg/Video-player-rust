# Dependency registry

These are candidates from the implementation brief. Verify release availability, compatibility, features and licence metadata before pinning any dependency.

| Component | Starting version | Intended use and features | Upstream licence | Approximate upstream languages (source bytes) | Why this dependency fits |
| --- | --- | --- | --- | --- | --- |
| [Rust standard library](https://doc.rust-lang.org/std/) | Toolchain version | Shared protocol and standard tools | MIT OR Apache-2.0 | [Rust 99.8%, Assembly 0.2%](https://github.com/rust-lang/rust/tree/e25a27c333ec51e8c440bb867f8f2995dcca69c3/library/std) | Toolchain-provided collections, I/O, ownership-aware types and error handling reduce external dependencies. |
| [eframe / egui](https://github.com/emilk/egui) | 0.38.0 | Player UI with eframe defaults disabled and Wayland, Glow and default fonts requested | MIT OR Apache-2.0 | [eframe: Rust 100%](https://github.com/emilk/egui/tree/92ccb0e518fb6a21260defb04359369fbf8fc2b7/crates/eframe); [egui: Rust 100%](https://github.com/emilk/egui/tree/92ccb0e518fb6a21260defb04359369fbf8fc2b7/crates/egui) | Immediate-mode UI simplifies playback-state-driven controls; eframe integrates windowing and rendering, with selectable backends. |
| [glow](https://github.com/grovesNL/glow) | Resolved through eframe | Player OpenGL interface | MIT OR Apache-2.0 | [Rust 99.9%, Shell 0.1%](https://github.com/grovesNL/glow/tree/1558760f3a1c8ca7f6309415b7e406abd9861079) | Common OpenGL interface for UI rendering and libmpv integration; callers must manage context and resource lifetimes. |
| [zbus](https://docs.rs/zbus/latest/zbus/) | 6.6.0 | Launcher portal client with minimal client features | MIT | [Rust 99.6%, Shell 0.4%](https://github.com/z-galaxy/zbus/tree/45b1c83b3ea60b3df60cfb11f097b7a6d7e1decc) | Typed D-Bus proxies and serialization avoid hand-written wire-protocol parsing; Unix session-bus selection and portal permissions still matter. |
| [url](https://github.com/servo/rust-url) | 2.5.9 | Launcher file URI validation with minimal features | MIT OR Apache-2.0 | [Rust 100%](https://github.com/servo/rust-url/tree/ca8e7ca1e0840251799aeae2b9b53ce4a9aba293/url) | WHATWG URL parsing and file-URL conversion avoid ad hoc string parsing; application policy must separately reject disallowed schemes and hosts. |
| [rustix](https://github.com/bytecodealliance/rustix) | 1.1.6 | Linux file descriptors and system calls | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | [Rust 99.9%, JavaScript 0.1%](https://github.com/bytecodealliance/rustix/tree/2d70724a038a44ecce58610e2b0fab47faa438d0) | Typed descriptors, flags and syscall wrappers reduce raw FFI and descriptor-ownership mistakes in Unix IPC and file access. |
| [Landlock](https://landlock.io/) | 0.4.8 | Worker file write and truncate confinement | MIT OR Apache-2.0 | [Rust 99.6%, Shell 0.4%](https://github.com/landlock-lsm/rust-landlock/tree/a05c417578557827ddedabe130615bef1e9de376) | Rust abstractions for kernel-enforced, unprivileged confinement restrict worker filesystem access. Check kernel ABI support and require enforcement of the intended rules. |
| [Freedesktop SDK](https://freedesktop-sdk.gitlab.io/documentation/) | 26.08 | Flatpak SDK and platform libraries | Per component | No single meaningful percentage; [BuildStream definitions and multiple upstream components](https://freedesktop-sdk.gitlab.io/documentation/getting-started/) | Versioned Flatpak platform and SDK reduce the need to bundle and independently maintain every system library; runtime updates and sandbox permissions remain essential. |
| [libmpv](https://github.com/mpv-player/mpv/blob/master/Copyright) | 0.42.0 | Player client and OpenGL rendering APIs | GPL-2.0-or-later by default | [C 77.0%, C/C++ headers 11.1%, Lua 5.9%, Swift 2.3%, Meson 1.2%, Python 0.8%, Objective-C 0.6%, Shell 0.4%, JavaScript 0.4%, C++ 0.3%](https://github.com/mpv-player/mpv/tree/afd386480c27e8556e9fdef503a9ca82ab754d4f) | Embeddable client and render APIs provide playback control, timing, seeking and rendering without implementing a custom media engine. Native code and FFI require careful isolation and lifetime management. |
| [FFmpeg](https://ffmpeg.org/legal.html) | 9.1 candidate | Required local demuxers and decoders | LGPL-2.1-or-later by default, build-dependent | [C 73.9%, C/C++ headers 14.6%, Assembly 8.3%, Make 1.8%, GLSL 0.4%, C++ 0.3%, JavaScript 0.3%, other under 1%](https://github.com/FFmpeg/FFmpeg/tree/3166f4523bb7c31e18fdcc498d41fc5c284a21ab) | Extensive container and codec support with optimized decoding avoids custom media parsers. Limit enabled components where practical and keep untrusted-media decoding patched and sandboxed. |
| [libass](https://github.com/libass/libass) | Runtime-compatible | Subtitle rendering | ISC | [C 60.9%, C/C++ headers 18.6%, Assembly 16.0%, Meson 1.8%, Autoconf 1.6%, Python 0.6%, M4 0.6%, Shell 0.1%](https://github.com/libass/libass/tree/49f9be0be47a5fc9e0903a80b1e9b353f2b33f29) | Dedicated ASS/SSA subtitle rendering supports styling, positioning and optimized compositing without custom subtitle parsing. |
| [libplacebo](https://github.com/haasn/libplacebo) | Runtime-compatible | Video processing | LGPL-2.1-or-later | [C 74.1%, C/C++ headers 23.1%, Meson 1.6%, Python 0.8%, C++ 0.3%](https://github.com/haasn/libplacebo/tree/d190639b1d07e2195560f8b7c1ebbcbed014bf53) | GPU-oriented image processing supports scaling, color management and tone mapping; availability and performance depend on the selected renderer and GPU. |
| [libva](https://github.com/intel/libva) | Runtime-compatible | VA-API | MIT | [C 42.0%, C/C++ headers 55.1%, Meson 1.3%, Autoconf 0.9%, Shell 0.7%](https://github.com/intel/libva/tree/20c92c8a306e9a72bc2985ee81f95447f4a1416e) | Standardized VA-API access to video acceleration enables hardware decoding through supported drivers rather than vendor-specific code in the player. |
| [Intel Media Driver](https://github.com/intel/media-driver), [Mesa](https://mesa3d.org/) and [EGL](https://www.khronos.org/egl/) | Runtime graphics stack | Intel decoding and graphics | Per component | Intel Media Driver: [C 45.7%, C/C++ headers 30.5%, C++ 21.1%, Assembly 1.7%, CMake 0.9%, other under 0.1%](https://github.com/intel/media-driver/tree/daf46680104dae2127792fc527b318d0a32c46f9); Mesa: [C 47.0%, C/C++ headers 28.3%, C++ 17.1%, Python 2.8%, Rust 2.6%, Assembly 1.0%, other 1.2%](https://github.com/chaotic-cx/mesa-mirror/tree/8867770e29927ed8e2e7633519c123c871f45f9c) (mirror); EGL: implementation-dependent, C API ([Mesa EGL](https://docs.mesa3d.org/egl.html)) | Intel Media Driver offloads supported codecs to dedicated media hardware; Mesa supplies Linux graphics drivers and rendering APIs; EGL standardizes context and surface management. Hardware and driver compatibility govern acceleration. |
| [Wayland](https://wayland.freedesktop.org/) and [PulseAudio](https://www.freedesktop.org/wiki/Software/PulseAudio/) | Runtime-compatible | Display and audio | MIT and LGPL-2.1-or-later client libraries, respectively | Wayland: [C 52.8%, C/C++ headers 43.4%, Meson 2.5%, Python 0.8%, Shell 0.5%, other under 0.1%](https://github.com/wayland-mirror/wayland/tree/f2ecaa61a3a82944ae069de5413104ab7ba2109f) (mirror); PulseAudio: [C 85.6%, C/C++ headers 12.6%, Meson 1.3%, Python 0.2%, C++ 0.2%, Shell 0.1%](https://github.com/pulseaudio/pulseaudio/tree/5ec2aec56abe49d114238f45d20ef1cebcf9b75c) | Wayland provides compositor-mediated display and input without requiring X11; PulseAudio's client API delegates audio mixing, routing and device management to a compatible audio server. |
| [FreeType](https://freetype.org/), [HarfBuzz](https://github.com/harfbuzz/harfbuzz) and [Fontconfig](https://www.freedesktop.org/wiki/Software/fontconfig/) | Runtime-compatible | Fonts and text shaping | FreeType License OR GPL-2.0-or-later, HarfBuzz MIT-style, Fontconfig MIT-style | FreeType: [C 59.6%, C/C++ headers 34.7%, Python 2.1%, Make 2.0%, M4 0.5%, CMake 0.5%, Meson 0.2%, Perl 0.2%, Shell 0.1%, other under 0.1%](https://github.com/freetype/freetype/tree/cee8c45a74ccf249caad9d926d0d8f11e283f5c8); HarfBuzz: [C++ 74.5%, C 14.5%, C/C++ headers 4.6%, Python 3.4%, Meson 1.1%, Rust 0.9%, CMake 0.5%, GLSL 0.3%, Shell 0.2%, Objective-C++ 0.1%](https://github.com/harfbuzz/harfbuzz/tree/455633725467978788ac9742984d4fa23675aa44); Fontconfig: [C 58.1%, Rust 14.9%, Python 14.7%, C/C++ headers 7.4%, Meson 3.9%, Shell 1.0%, C++ 0.1%](https://github.com/fontconfig/fontconfig/tree/82715a15b1e1316c31be838071075e7386521e67) | FreeType rasterizes glyphs, HarfBuzz shapes complex scripts and Fontconfig resolves system fonts and fallback choices. Together they support multilingual subtitles without custom font parsing or shaping. |

Language estimates (checked 10 December 2026) are calculated from tracked file sizes in the linked upstream Git trees, not from GitHub Linguist or compiled binaries. The Rust standard library, eframe, egui and url use their respective source subtrees; other measured entries use the full upstream repository or identified mirror. The denominator includes recognized programming, shader and build-script files by extension (including `.rs`, `.c`, `.h`, C++ extensions, assembly, scripting languages, Make, Meson, CMake and Autoconf); symlinks, documentation, assets and unrecognized extensions are excluded. `.h` files are counted separately as C/C++ headers because their extension does not establish a language. Generated sources, tests, tooling and code for other platforms may be included. Values are rounded independently; minor languages may be grouped or omitted. These are source snapshots, not measurements of the pinned releases, the selected Flatpak build or transitive/native dependencies, and are not a security rating. Recheck exact release sources and enabled features during build verification.

Prefer maintained runtime libraries. Record the resolved versions, build options and licence notices before distributing binaries.

## Freedesktop SDK 26.08 native inventory

On 10 December 2026, upstream listed MPV 0.42.0 and FFmpeg 9.1 as the latest stable releases. The MPV release requires libass, libplacebo and six FFmpeg libraries. ABI verification and component selection are pending. [MPV release](https://github.com/mpv-player/mpv/releases/tag/v0.42.0) · [MPV Meson dependencies](https://github.com/mpv-player/mpv/blob/v0.42.0/meson.build) · [FFmpeg releases](https://ffmpeg.org/download.html)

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

The Freedesktop SDK 26.08.6 source pins FFmpeg 8.1.4 and explicitly disables H.264 and HEVC decoders in its base build. The native build needs those decoders to satisfy the playback allowlist. [FFmpeg source pin](https://gitlab.com/freedesktop-sdk/freedesktop-sdk/-/blob/c5c56bafc5ffd18a979e91622533d0b6bc1b9406/elements/include/ffmpeg.yml) · [SDK codec configuration](https://gitlab.com/freedesktop-sdk/freedesktop-sdk/-/blob/c5c56bafc5ffd18a979e91622533d0b6bc1b9406/elements/components/ffmpeg.bst)

## Verified Rust dependency resolution

The launcher pins `zbus` 6.6.0 with `default-rt` and `proxy`, `url` 2.5.9 with `std`, and `rustix` 1.1.6 with `fs` and `std`. All disable default features. The zbus runtime enables Unix and TCP transport support upstream. The launcher must use the Unix session bus, and the Flatpak must deny runtime network access. The launcher uses the already resolved `zruntime` 0.2.4 directly with its `runtime` and `helper` features to enforce startup and shutdown deadlines on the same runtime as zbus. This adds no crate to the resolved dependency set.

The player pins `landlock` 0.4.8 to apply file write and truncate restrictions before Ready. The player also pins `eframe` 0.38.0 with `wayland`, `glow`, and `default_fonts` and disables defaults. The protocol crate uses the standard library and the existing rustix 1.1.6 crate with `fs`, `net`, and `std` enabled. Rustix creates the unnamed Unix sequenced-packet sockets and validates the type and access mode of received descriptors.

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
| moxcms | 0.8.1 | BSD-3-Clause OR Apache-2.0 |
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
| pxfm | 0.1.30 | BSD-3-Clause OR Apache-2.0 |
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
