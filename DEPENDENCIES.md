# Dependency registry

These are candidates from the implementation brief. Verify release availability, compatibility, features and licence metadata before pinning any dependency.

| Component | Starting version | Intended use and features | Upstream licence |
| --- | --- | --- | --- |
| [Rust standard library](https://doc.rust-lang.org/std/) | Toolchain version | Shared protocol and standard tools | MIT OR Apache-2.0 |
| [eframe / egui](https://github.com/emilk/egui) | 0.38.0 | Player UI with eframe defaults disabled and Wayland, Glow and default fonts requested | MIT OR Apache-2.0 |
| [glow](https://github.com/grovesNL/glow) | Resolved through eframe | Player OpenGL interface | MIT OR Apache-2.0 |
| [zbus](https://docs.rs/zbus/latest/zbus/) | 6.6.0 | Launcher portal client with minimal client features | MIT |
| [url](https://github.com/servo/rust-url) | 2.5.9 | Launcher file URI validation with minimal features | MIT OR Apache-2.0 |
| [rustix](https://github.com/bytecodealliance/rustix) | 1.1.6 | Linux file descriptors and system calls | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| [Freedesktop SDK](https://freedesktop-sdk.gitlab.io/documentation/) | 26.08 | Flatpak SDK and platform libraries | Per component |
| [libmpv](https://github.com/mpv-player/mpv/blob/master/Copyright) | 0.42.0 | Player client and OpenGL rendering APIs | GPL-2.0-or-later by default |
| [FFmpeg](https://ffmpeg.org/legal.html) | Pending runtime and build verification | Required local demuxers and decoders | LGPL-2.1-or-later by default, build-dependent |
| [libass](https://github.com/libass/libass) | Runtime-compatible | Subtitle rendering | ISC |
| [libplacebo](https://github.com/haasn/libplacebo) | Runtime-compatible | Video processing | LGPL-2.1-or-later |
| [libva](https://github.com/intel/libva) | Runtime-compatible | VA-API | MIT |
| [Intel Media Driver](https://github.com/intel/media-driver), [Mesa](https://mesa3d.org/) and [EGL](https://www.khronos.org/egl/) | Runtime graphics stack | Intel decoding and graphics | Per component |
| [Wayland](https://wayland.freedesktop.org/) and [PulseAudio](https://www.freedesktop.org/wiki/Software/PulseAudio/) | Runtime-compatible | Display and audio | MIT and LGPL-2.1-or-later client libraries, respectively |
| [FreeType](https://freetype.org/), [HarfBuzz](https://github.com/harfbuzz/harfbuzz) and [Fontconfig](https://www.freedesktop.org/wiki/Software/fontconfig/) | Runtime-compatible | Fonts and text shaping | FreeType License OR GPL-2.0-or-later, HarfBuzz MIT-style, Fontconfig MIT-style |

Prefer maintained runtime libraries. Record the resolved versions, build options and licence notices before distributing binaries.
