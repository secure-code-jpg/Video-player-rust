# Flatpak GUI smoke test

Run the installed Flatpak from a terminal so you can capture any worker errors.

```sh
flatpak run io.github.secure_code_jpg.VideoPlayer 2>&1 | tee video-player-gui.log
```

Have a short supported HEVC or AV1 clip and a second supported clip ready. To
exercise the error path, save a short text file with a `.mp4` extension. The
player probes the content, so this should display an error.

| Check | Expected |
| --- | --- |
| Start the app, open the chooser, then cancel | The same window stays open and Open is usable. |
| Select the short clip | Playback starts and the timeline shows the selected clip's duration. A loading label may be visible briefly. |
| Pause, drag the timeline, and resume | The pause button changes to Play, the drag seeks, and playback resumes from the new position. |
| During playback, leave the mouse and keyboard alone for three seconds, then move the pointer | The controls and cursor hide after three seconds and return on movement. Pausing with Space reveals the controls. |
| Press H, then Escape | H hides the controls and cursor. Escape restores the controls and exits fullscreen if active. |
| Select the second clip during playback | The same window starts the replacement clip without carrying over the previous timeline. |
| Let a clip finish | The window stays open, playback controls clear, and Open can select another clip. |
| Select the text file, then select a supported clip | The window shows a playback error, and selecting the supported clip recovers in the same window. |
| Open an SRT, ASS or SSA file through Subtitles | The subtitle appears. Off and another track switch without reloading the video. |
| Try a supported embedded track | Only a track number and any short language tag appear. The subtitle stays synchronized across seeking, pause, speed changes and fullscreen. |
| Replace a subtitled video | The replacement starts with subtitles off and offers its own tracks. |
| Shrink the window and test fullscreen | Record any clipped controls, aspect-ratio issues, or timeline problems. Record your display scaling if you see layout issues. |

Report the first failing check, the terminal error if there is one, and whether
the window is still open.


## Secureblue results

On the build from commit `e30235c`, the original 1080p HEVC Main 10 clip
played successfully. Natural end-of-file left the window open for another clip.
An invalid MP4 displayed an error, and opening a supported clip recovered in
the same window. The automatic overlay timeout also passed on commit `400de94`.

In the 11 December follow-up, the Secureblue maintainer reported that resize,
fullscreen, and minimise/restore worked. The embedded and external subtitle
checks also passed, including switching, disabling, and synchronization
through seeking, pausing, speed changes, and fullscreen. The report did not
specify a display scale or the resolution and frame rate of a separate high-resolution clip.
