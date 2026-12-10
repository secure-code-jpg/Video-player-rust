# Video Player

An offline video player for x86-64 Linux, designed for Wayland and Flatpak. The target is local MP4 and MKV playback with embedded and external subtitles, Intel VA-API decoding, and a minimal egui interface.

The trusted launcher uses the desktop FileChooser portal to obtain access to user-selected files and hand read-only descriptors to a restricted worker. The worker requires a Linux kernel with Landlock ABI 3 or later enabled. The playback process will use libmpv for decoding and OpenGL for rendering. Each video will open in a fresh sandbox.

The project is in initial development. See [TASKS.md](TASKS.md) for the implementation roadmap.

## Licence

This project is licensed under the GNU Affero General Public License, version 3 or, at your option, any later version (`AGPL-3.0-or-later`). See [LICENSE](LICENSE).
