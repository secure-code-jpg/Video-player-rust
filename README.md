# Video Player

An offline video player for x86-64 Linux, designed for Wayland and Flatpak. It plays H.264, HEVC, and AV1 video in MP4 and MKV with embedded and external subtitles, Intel VA-API decoding, and a minimal egui interface.

The trusted launcher uses the desktop FileChooser portal to obtain access to user-selected files and hand read-only descriptors to a restricted worker. The worker requires a Linux kernel with Landlock ABI 3 or later enabled. The playback worker uses libmpv for decoding and OpenGL for rendering. The same restricted worker can open replacement videos from the chooser.

The project is in initial development. See [TASKS.md](TASKS.md) for the implementation roadmap.

## Build and run the test Flatpak

Use an x86-64 Linux Wayland session with Flatpak 1.18.6 or later, `flatpak-builder`, and a kernel with Landlock ABI 3 or later. Run these commands from the repository root.

```sh
flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
flatpak-builder --user --install --install-deps-from=flathub flatpak-build flatpak/io.github.secure_code_jpg.VideoPlayer.json
flatpak run io.github.secure_code_jpg.VideoPlayer
```

The first build downloads the Freedesktop 26.08 SDK and pinned sources, including Rust, FFmpeg and libmpv. Use an empty output directory when starting a separate build.

## Subtitles

During playback, open **Subtitles** to select an embedded SRT or ASS/SSA track,
turn subtitles off, or choose a local `.srt`, `.ass`, or `.ssa` file. External files
must be at most 16 MiB at selection, and up to four can be opened per video.
Each new video starts with subtitles off. Rendering uses fonts available
through Fontconfig. Embedded fonts are disabled.

## Licence

This project is licensed under the GNU Affero General Public License, version 3 or, at your option, any later version (`AGPL-3.0-or-later`). See [LICENSE](LICENSE).
