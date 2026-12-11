# Performance measurements

No measurements have been recorded.

Record the commit, Flatpak runtime, Intel GPU and driver, host, media format and codec, playback settings, and run length for each result. Use standalone mpv with comparable settings as the baseline.

| Scenario | Metric | Player | Baseline | Conditions |
| --- | --- | --- | --- | --- |
| Startup | Time to first window | Pending | Pending | |
| Local playback | CPU, RSS, GPU use, dropped frames | Pending | Pending | |
| Open and close 100 videos | Descriptor, process and memory growth | Pending | Pending | |
| Eight-hour playback | Resource growth and playback stability | Pending | Pending | |

Record raw measurements or their source and distinguish hardware and software decoding runs. See [TASKS.md](TASKS.md) for the performance gates.


## Phase 11 host validation

The Intel Meteor Lake host's VA-API driver and Flatpak runtime availability, plus read/write access checks for `/dev/dri/renderD128` from inside the installed Flatpak sandbox, were verified. See [Phase 11 hardware validation](docs/phase-11-intel-hardware-validation.md). This is environment evidence, not a measured playback benchmark; no CPU, RSS, GPU-engine, dropped-frame or decoder-selection measurements were supplied.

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
