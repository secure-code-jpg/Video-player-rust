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
