# Video Player

An offline video player for x86-64 Linux, designed for Wayland and Flatpak. It plays H.264, HEVC, and AV1 video in MP4 and MKV with embedded and external subtitles, Intel VA-API decoding, and a minimal egui interface.

The trusted launcher uses the desktop FileChooser portal to obtain access to user-selected files and hand read-only descriptors to a restricted worker. The worker requires a Linux kernel with Landlock ABI 3 or later enabled. The playback worker uses libmpv for decoding and OpenGL for rendering. The same restricted worker can open replacement videos from the chooser.

The project is in initial development. See [TASKS.md](TASKS.md) for the implementation roadmap.

## Build and run the test Flatpak

Use an x86-64 Linux Wayland session, `flatpak-builder`, and a kernel with Landlock ABI 3 or later. The minimum Flatpak versions are 1.18.6 on the 1.18 series and 1.19.4 on the 1.19 series. Run these commands from the repository root.

```sh
flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
flatpak-builder --user --install --install-deps-from=flathub flatpak-build flatpak/io.github.secure_code_jpg.VideoPlayer.json
flatpak run io.github.secure_code_jpg.VideoPlayer
```

The first build downloads the Freedesktop 26.08 SDK and pinned sources, including Rust, FFmpeg and libmpv. Use an empty output directory when starting a separate build.

If Secureblue reports `Permission denied` from `flatpak-validate-icon` at
the export step, reuse the finished build directory.

```sh
flatpak build-export --disable-sandbox flatpak-local-repo flatpak-build &&
flatpak build-bundle flatpak-local-repo video-player.flatpak io.github.secure_code_jpg.VideoPlayer &&
flatpak install --user --reinstall ./video-player.flatpak
```

The export option applies to the icon validator. The app still runs through
Flatpak with its runtime sandbox.

## Subtitles

During playback, open **Subtitles** to select an embedded SRT or ASS/SSA track,
turn subtitles off, or choose a local `.srt`, `.ass`, or `.ssa` file. External files
must be at most 16 MiB at selection, and up to four can be opened per video.
Each new video starts with subtitles off. Rendering uses fonts available
through Fontconfig. Embedded fonts are disabled.

The Subtitles menu shows the current timing offset. Press **Y** to show
subtitles 200 ms sooner or **U** to show them 200 ms later. The offset resets
when another video opens.

## Audio tracks

During playback, open **Audio** to switch tracks. The menu shows the selected
track and any available language tag. Each new video starts with automatic
audio track selection.

## Playback controls

Scroll up or down over the video to change volume. The player briefly
displays the volume and other playback changes above the picture. Speed,
volume, and mute carry over when you open another video in the same session.
A new launch starts at normal speed and full volume with mute off.

## Licence

This project is licensed under the GNU Affero General Public License, version 3 or, at your option, any later version (`AGPL-3.0-or-later`). See [LICENSE](LICENSE).
