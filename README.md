# plain video

plain video is an offline video player for x86-64 Linux, designed for Wayland and Flatpak. It plays H.264, HEVC, and AV1 video in MP4 and MKV with embedded and external subtitles, Intel VA-API decoding, and a minimal egui interface.

The trusted launcher uses the desktop FileChooser portal to obtain access to user-selected files and hand read-only descriptors to a restricted worker. The worker requires a Linux kernel with Landlock ABI 5 or later enabled. The playback worker uses libmpv for decoding and OpenGL for rendering. The same restricted worker can open replacement videos from the chooser.

The project is in initial development. See [TASKS.md](TASKS.md) for the implementation roadmap.

## Download the Flatpak

Download `video-player.flatpak` and `video-player.flatpak.sha256` from the [latest release](https://github.com/secure-code-jpg/Video-player-rust/releases/latest). Save them together and run `sha256sum -c video-player.flatpak.sha256` before installation.

On Mondays, [Weekly Flatpak](.github/workflows/weekly.yml) publishes the verified `main` build and its SHA-256 checksum if the build is new. Tuesday is a retry. Cleanup runs even without a new build and removes published releases older than two calendar months, keeping the latest release and every Git tag.

For a development build, open [Build Flatpak](https://github.com/secure-code-jpg/Video-player-rust/actions/workflows/build-flatpak.yml) and select **Run workflow**. Leave **release_tag** blank. Extract the single `video-player.flatpak` file from the resulting ZIP within one day. Maintainers can publish both release downloads by running the workflow on `main` with a new version tag such as `v2.0`.

Run these commands from the directory containing the Flatpak.

```sh
flatpak install --user --reinstall ./video-player.flatpak
flatpak run io.github.secure_code_jpg.VideoPlayer
```

## Open MP4 files

In your file manager, choose **Open With → plain video** for an MP4. Set it
as the default for MP4 files to start playback on double-click. Selecting
several MP4s opens one new window per file. Existing windows keep playing.
Opening the app without a file still shows the empty player.

## Build and run the test Flatpak

Use an x86-64 Linux Wayland session, `flatpak-builder`, and a kernel with Landlock ABI 5 or later. The minimum Flatpak versions are 1.18.6 on the 1.18 series and 1.19.4 on the 1.19 series. Add Flathub to your user installation once.

```sh
flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
```

The build script uses Python 3.11+ (standard library only) to generate
`flatpak/cargo-sources.json` from `Cargo.lock`. Flatpak Builder verifies each
crate against its locked SHA-256 before Cargo builds offline.

From the checkout, build and install after each source update.

```sh
./tools/build-flatpak.sh --install
flatpak run io.github.secure_code_jpg.VideoPlayer
```

The script saves `video-player.flatpak` in the repository root and reuses
cached build stages. Debug files stay in the local build directory. Omit
`--install` to build the bundle alone. The first build downloads the
Freedesktop 26.08 SDK and the pinned sources.

On Secureblue, add `--secureblue` if `flatpak-validate-icon` reports
`Permission denied` during export. This option applies to the export step.
Set `FLATPAK_BUILD_JOBS=1` to reduce peak memory during compilation. The
script defaults to two build jobs.

## Subtitles

During playback, open **Subtitles** to select an embedded SRT or ASS/SSA track,
turn subtitles off, or choose a local `.srt`, `.ass`, or `.ssa` file. External files
must be at most 16 MiB at selection, and up to four can be opened per video.
Each new video starts with subtitles off. Rendering uses fonts available
through Fontconfig. Embedded fonts are disabled.

The Flatpak groups rolling YouTube captions in external SRT files into
two-line blocks during playback. The original file stays unchanged.
Embedded tracks and ASS/SSA files keep their original timing.

For overlapping single-line cues, the player shows lines 1 and 2 when
line 1 starts, then replaces both when line 3 starts. A gap of at least
three seconds restarts pairing. In [overlapping-captions.srt](docs/overlapping-captions.srt),
the first pair should appear at 0.360 s, the second at 6.160 s and the
third at 11.440 s. The last line appears alone at 13.960 s.

For captions with repeated text, load [rolling-captions.srt](docs/rolling-captions.srt) at
the start of a video. Lines one and two should appear together from 0–4 s,
then three and four from 4–8 s, then line five alone from 8–10 s. Seek
back to 5 s to check the second pair. The two ordinary cues at 11 s and
13 s should still share a line.

The Subtitles menu shows the current timing offset. Press **Y** to show
subtitles 200 ms sooner or **U** to show them 200 ms later. The offset resets
when another video opens.

## Audio tracks

During playback, open **Audio** to switch tracks. The menu shows the selected
track and any available language tag. Each new video starts with automatic
audio track selection.

Choose **Audio → Open audio track…** during playback to load a separate AAC
(in M4A or raw AAC), MP3, or FLAC file. The player selects the added track and keeps the
original tracks available in the menu. You can add up to four audio files
per video. Added tracks are released when playback ends or the video changes.

## Playback controls

Press `]` to speed up and `[` to slow down in 0.1× steps, from 0.1× to 5×.
Press Backspace to return to 1×.

Scroll up or down over the video to change volume. The player briefly
displays the volume and other playback changes above the picture. Speed,
volume, and mute carry over when you open another video in the same session.
A new launch starts at normal speed and full volume with mute off.

## Licence

This project is licensed under the GNU Affero General Public License, version 3 or, at your option, any later version (`AGPL-3.0-or-later`). See [LICENSE](LICENSE).
