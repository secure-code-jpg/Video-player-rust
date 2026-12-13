# Performance measurements

Controlled before-and-after playback measurements remain open.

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

## Memory after playback

On Secureblue, anonymous PSS measured 21.4 MiB in a fresh empty window,
129.7 MiB during playback, and 131.9 MiB after EOF in the same worker.
Earlier runs also showed PSS increasing when the clip was opened again
after EOF.

The worker now runs the idle renderer reset in its OpenGL paint callback
with the same context and state setup as regular rendering. On glibc, it
then asks the allocator to return free pages to the OS once. Compare
anonymous PSS one minute after EOF using the same clip and window size.

The maintainer reported these follow-up snapshots from one worker on
Secureblue after the cleanup change in `6c4ec37`.

| Stage | Total PSS | Anonymous PSS |
| --- | ---: | ---: |
| Fresh empty window | 64.5 MiB | 21.3 MiB |
| During playback | 161.4 MiB | 113.9 MiB |
| After EOF | 123.2 MiB | 73.3 MiB |

Anonymous PSS fell 40.6 MiB from the playback reading and was 58.6 MiB below
the earlier post-EOF reading. The post-EOF worker still held 52.0 MiB more
anonymous PSS than at startup. Retention over repeated replacements remains
unmeasured on this build.

## Secureblue playback and bundle audit

In the supplied 1080p trace, steady playback used roughly 7–9% of one
logical CPU core. Pause intervals settled at 0.00%. One Intel GPU snapshot
showed 6.34% aggregate Render/3D use and 2.39% aggregate Video use. These
samples show headroom on this workload. They do not identify a bottleneck
or establish frame-drop rates.

Inspection of the supplied 0.4 beta bundle found 18.6 MiB of debug payload
and 0.24 MiB of FFmpeg example sources in the app files. The build script
now excludes the debug payload at export, and the manifest removes the
examples during cleanup. The debug files remain available in the local
build directory. Re-exporting the same supplied binaries in a scratch
repository reduced the compressed test bundle from 14.84 MB to 7.25 MB.
The exported player binary matched byte-for-byte. The savings apply to
package size and export work.

ELF inspection found Wayland, EGL, DRM and VA-API dependencies in the
bundled libmpv. The player, libmpv and bundled FFmpeg libraries had no
direct X11, GLX or libva-x11 link. The user's process map places those
libraries under the Freedesktop runtime and graphics extension. The
resolved Linux Rust feature tree uses Wayland and Glow with X11 disabled.

The manifest disables libmpv's standalone Wayland EGL video output. The
player supplies its own EGL context to the libmpv render API. Wayland
VA-API and DRM remain enabled because libmpv's OpenGL DMA-BUF interop
depends on EGL and its DRM dependency. The updated native configuration
still needs a playback check on Intel.
[libmpv build feature definitions](https://github.com/mpv-player/mpv/blob/v0.42.0/meson.build)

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
worker PID. CPU is expressed as a percentage of one logical core. With
`--pss`, the sampler includes total, anonymous, file-backed and shared PSS
along with private dirty memory. These fields require access to
`smaps_rollup`. For a frame-pacing run, leave PSS off to avoid page-walk
overhead.

```sh
ps -C player -o pid,comm
python3 tools/sample-playback.py PLAYER_PID --interval 5 --samples 12 --pss > playback.csv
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

## Asynchronous audio and subtitle menus

A temporary harness exercised the real egui popups and libmpv 0.42 render
context before (`3c0e4c7`) and after the async change. This was a debug build
on two CPU cores with headless Weston, an 800×450 software OpenGL window,
software H.264 decoding and null audio output. The host lacked Landlock and
an Intel GPU, so the harness ran the window directly with synthetic clips.
The production worker still requires confinement.

Each seek run alternated the two menus 18 times and sought six times.
The table covers the 12 opens with forced cache invalidation per clip.
The maximum measures time spent in a single menu metadata call on the UI
thread. The median measures elapsed time from popup content entry until
the first track could be listed, including any intervening render passes.

| Clip | Max UI call before | Max UI call after | Median to first track before | Median to first track after |
| --- | ---: | ---: | ---: | ---: |
| 1080p, 3 tracks | 183.46 ms | 0.38 ms | 0.90 ms | 71.64 ms |
| 4K, 3 tracks | 283.20 ms | 0.11 ms | 0.82 ms | 211.87 ms |
| 160×90, 64 tracks | 195.82 ms | 1.05 ms | 4.75 ms | 34.25 ms |

The popup can show loading status immediately. Uncached choices arrive on
later passes. The 64-track scan finished in a median 335.69 ms and exposed
rows progressively. Replacing that clip with 19 replies pending cleared the
old rows immediately. Stopping with another 19 pending left zero outstanding
replies and zero cached rows at end of playback.

Separate 10-second, 24 fps runs with 12 menu opens and no seeking recorded
72 → 74 output drops at 1080p and 186 → 186 at 4K. Decoder drops were zero.
These single runs were limited by software rendering. They cannot establish
a frame-rate or energy improvement on Intel hardware.

## Timeline activity after a failed file selection

A headless Weston run used the window and libmpv event loop with software
decoding, null audio and a local H.264 clip at approximately 24 fps. After a
selection error, the first 1.5-second sample with controls visible recorded
36 position events and 36 UI draws. A second 1.5-second sample after auto-hide
recorded zero position events and 36 UI draws. Playback continued throughout.

In separate paused and idle runs the notice expired after 3.01 and 3.02 seconds
respectively. Both recorded zero UI draws in the 1.5-second sample after
expiration. These counts measure event activity. Energy use was not measured.
