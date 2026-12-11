# Performance measurements

End-to-end playback measurements are pending.

Record the commit, Flatpak runtime, Intel GPU and driver, host, media format and codec, playback settings, and run length for each result. Use standalone mpv with comparable settings as the baseline.

| Scenario | Metric | Player | Baseline | Conditions |
| --- | --- | --- | --- | --- |
| Startup | Time to first window | Pending | Pending | |
| Local playback | CPU, RSS, GPU use, dropped frames | Pending | Pending | |
| High-resolution playback | A/V sync, dropped frames, decoder, CPU, RSS, GPU use | Pending | Pending | HEVC Main 10 and AV1 Main, native Wayland |
| Open and close 100 videos | Descriptor, process and memory growth | Pending | Pending | |
| Eight-hour playback | Resource growth and playback stability | Pending | Pending | |

Record raw measurements or their source and distinguish hardware and software decoding runs. See [TASKS.md](TASKS.md) for the performance gates.


## Phase 11 host validation

The Secureblue maintainer reported spot readings of approximately 15% GPU,
3% CPU, and a RAM reading of about 250. The memory unit, monitoring tool,
and sampling interval were unspecified. The supplied `intel_gpu_top` log
independently attributes about 3.8% Video engine activity to the player in
two complete samples. [Intel host log summary](docs/phase-11-intel-hardware-validation.md#confirmed-hardware-decoding)

A matched baseline, measured resource retention across repeated replacements,
and dropped-frame measurements remain pending.

The Secureblue test clip identified by `ffprobe` is AV1 Main at 3840×2160
and 30 fps. The maintainer confirmed playback, seeking and replacing the
video in the same window on the rebuilt Flatpak with the worker data limit.
Decoder selection, frame-drop counts and resource samples for this clip are
pending.

## Demux buffer budget

The pinned libmpv defaults to 150 MiB for the forward demux queue and 50 MiB
for the back queue. This build requests 32 MiB and 8 MiB respectively.
The back queue applies when the demux cache is active. These are configured
limits, and libmpv allows some packet-level overshoot. Actual RSS savings and
high-bitrate seek performance remain unmeasured.

For a comparable baseline, use commit `e7cde71` and the same Flatpak runtime,
video, decoder mode, window dimensions, and playback interval. Record worker
RSS while idle, after 60 seconds of playback, after repeated forward and
backward seeks, and after returning to idle. A Linux host can sample the
worker with `ps -C player -o pid,rss,nlwp,%cpu,comm`; RSS is shown in KiB.

## Playback and renderer baseline

Use the same runtime, desktop, driver and clip at baseline commit `0a47657`
and the audit build. Record the input codec, bit depth, frame rate, bitrate,
and dimensions. Keep output dimensions and display refresh fixed across the
comparison. Record whether the video is scaled to the display or window. Record the selected decoder and Intel Video and Render/3D
metrics alongside the process samples.

The Python 3.10+ host sampler streams CPU, RSS, thread and descriptor counts for one
worker PID. CPU is expressed as a percentage of one logical core. Optional
PSS apportions shared pages and requires access to `smaps_rollup`. For a
frame-pacing run, leave PSS off to avoid page-walk overhead.

```sh
ps -C player -o pid,comm
python3 tools/sample-playback.py PLAYER_PID --interval 5 --samples 12 > playback.csv
python3 tools/sample-playback.py PLAYER_PID --interval 10 --samples 2880 > eight-hour.csv
```

Include idle, steady playback, seek, pause, resize and end-of-file intervals.
Measure repeated replacements in one window and repeated worker exits
separately. After the last clip, compare RSS, device memory and open descriptors
with their idle baselines. Record frame drops and GPU activity alongside the
process samples.

An unpadded 4K UHD P010 frame occupies about 24 MiB before surface alignment
or driver metadata. Hardware decoder reference surfaces and OpenGL resources
are separate from the demux buffer limits. This is why the current implementation
keeps libmpv's automatic hardware surface sizing and compositor frame pacing.
4K throughput depends on the codec profile, driver, GPU and output mode.

The audit build uses bilinear chroma sampling. In libmpv 0.42's OpenGL
renderer, this avoids the separate full-resolution chroma upscaling pass for
subsampled sources. The trade-off is softer reconstruction around fine color
edges. Luma scaling, HDR tone mapping and frame-drop policy use the existing
settings. Record image quality and Render/3D engine use in the same comparison.

## Playback memory retention follow-up

The idle reset is requested after end-of-file and idle, with an OpenGL paint
callback fallback if the original EGL context is not current during logic.
An accepted load cancels the obsolete idle request; active playback
continues through the existing render path. No cache, decoding or sandbox
limits are changed. This addresses a possible missed idle reset, not a proven
cause of memory growth during uninterrupted playback.

The host sampler now records anonymous, file-backed and shared PSS and private
dirty memory when `--pss` is selected. Compare the baseline and fix branch on
the same runtime and media, using one worker PID per run:

```sh
python3 tools/sample-playback.py "$(pgrep -n -x player)" --interval 10 --samples 360 --pss > retention.csv
```

Record the time of each transition: empty window, continuous playback, paused,
EOF/idle, replacement playback. Repeat with a fixed window size and the same
video. Look for a sustained anonymous PSS slope after warm-up, a rise after each
replacement, and increasing descriptor counts. An RSS plateau alone does not
prove that there is no leak. Actual Flatpak build, regression and hardware
measurements are pending.
