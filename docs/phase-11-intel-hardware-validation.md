# Phase 11 — Intel hardware validation

## Test environment

Results supplied by the application maintainer from the target machine. Test date: 11 December 2026.

| Item | Observed result |
| --- | --- |
| GPU | Intel Meteor Lake-P Graphics, PCI ID `8086:7d45`, revision 08 |
| Kernel driver | `i915` in use; `i915` and `xe` modules available |
| Display session | Wayland |
| Host VA-API | libva 2.24.0, VA-API 1.24 |
| Intel media driver | Intel iHD 26.4.0 (Full Feature Build) |
| VA-API initialization | Successful; `va_openDriver()` returned 0 |
| Host codec profiles | HEVC Main, HEVC Main10 and AV1 Profile 0 advertise `VAEntrypointVLD` |
| DRM nodes | `/dev/dri/card1` (226:1, root:video, mode 0660) and `/dev/dri/renderD128` (226:128, root:render, mode 0666) present |
| Flatpak GL drivers | `default`, `host` |
| Flatpak GL runtimes | Mesa GL default 25.08 and 26.08, including extra extensions, installed |
| Flatpak VA-API runtimes | Intel extension 25.08 and 26.08 installed |

## Task results

- **T152 — PASS (host/runtime availability).** The host Intel iHD driver initializes and advertises HEVC Main10 and AV1 decode profiles. The Flatpak Intel VA-API runtime extension for runtime 26.08 is installed.
- **T153 — PASS (sandbox access checks).** From inside `flatpak run --command=sh io.github.secure_code_jpg.VideoPlayer`, `/dev/dri/renderD128` exists and both `test -r` and `test -w` succeeded. The Intel iHD driver is also present in the app runtime at `/usr/lib/x86_64-linux-gnu/dri/intel-vaapi-driver/iHD_drv_video.so`. This verifies device-node access checks and driver-file presence; it does not by itself prove VA-API initialization or hardware decoding by libmpv.
- **T156 — PASS.** The maintainer reported **VA-API decoding** and the follow-up log shows Video engine activity attributed to the `player` process. See [Confirmed hardware decoding](#confirmed-hardware-decoding).
- **T157 — NOT TESTED.** No evidence yet establishes zero-copy or direct GPU-surface interoperability.
- **T158 — NOT TESTED by this report.** A working fallback must be demonstrated by forcing/inducing a hardware-decoding failure and confirming playback continues in software mode.
- **T159 — NOT TESTED.** No comparative codec benchmark supplied.

## Flatpak sandbox verification (T153)

Command executed:

```sh
flatpak run --command=sh io.github.secure_code_jpg.VideoPlayer -c '
ls -l /dev/dri
test -r /dev/dri/renderD128 && echo "Render readable"
test -w /dev/dri/renderD128 && echo "Render writable"
find /usr/lib /app/lib -name iHD_drv_video.so -print 2>/dev/null
'
```

Observed results:

- `/dev/dri/renderD128` present (major 226, minor 128; mode `0666`).
- `Render readable` printed.
- `Render writable` printed.
- Intel iHD driver found at `/usr/lib/x86_64-linux-gnu/dri/intel-vaapi-driver/iHD_drv_video.so`.

These checks were run inside the installed Flatpak app sandbox. They verify the sandbox's read/write access checks and the driver library's presence, not successful VA-API device initialization or actual decoder selection.

## GPU monitoring (T156)

Maintainer-supplied screenshot of `intel_gpu_top` on Intel Meteor Lake (Gen12), `/dev/dri/card1`:

| Engine | Busy |
| --- | --- |
| Render/3D | 13.03% |
| Blitter | 0.00% |
| Video | 0.00% |
| VideoEnhance | 0.00% |
| Compute | 0.00% |

The `player` process appears in the GPU client list. The values in the table are device-wide, not per-process percentages. This single sample is consistent with software decoding if the video was actively playing, but does not establish the decoder used, whether playback was active at capture time, or sustained engine utilization. This earlier capture predates the confirmed run below.

Earlier maintainer-supplied diagnostics also showed that the standalone Flatpak VaInfo 26.08 utility successfully initialized Intel iHD 26.3.5 and advertised HEVC Main10 and AV1 Profile 0 decoding. A separate host FFmpeg test using VA-API decoded a 1920×1080 HEVC Main10 sample for 20 seconds, outputting 480 frames with zero decode errors and exit code 0. These tests establish host decoding and standalone runtime driver functionality, not the application's actual decoder selection.

### Follow-up screen recording

Maintainer-supplied 8.566-second recording of `intel_gpu_top`, sampled at approximately one-second intervals. All readings are device-wide; the player is visible in the GPU client list, but the playback window and decoder property are not shown.

| Sample | Render/3D busy | Video busy |
| --- | --- | --- |
| 1 | 23.90% | 0.00% |
| 2 | 26.48% | 0.00% |
| 3 | 19.70% | 0.00% |
| 4 | 24.11% | 0.00% |
| 5 | 18.84% | 0.00% |
| 6 | 25.38% | 0.00% |
| 7 | 18.07% | 0.00% |
| 8 | 20.05% | 0.00% |

Arithmetic mean of the eight displayed Render/3D readings: 22.07%. Range: 18.07–26.48%. Video engine activity is 0.00% in every sampled frame. These are sampled display readings, not a continuous time-weighted benchmark. Recording/compositor activity may contribute to the Render/3D measurements.

The maintainer subsequently confirmed that the movie was actively playing throughout the recording. This strengthens the evidence for software decoding. The active decoder was unknown for this earlier run.

### Follow-up per-client JSON monitoring

The maintainer supplied a partial `intel_gpu_top` JSON log with two complete samples and an incomplete preceding sample. Only the two complete samples are tabulated below. The client is `player`, PID 3688.

| Sample | Duration (ms) | Device Render/3D (%) | Player Render/3D (%) | Device Video (%) | Player Video (%) |
| --- | --- | --- | --- | --- | --- |
| 1 | 1020.540677 | 9.263891 | 7.396054 | 0.000000 | 0.000000 |
| 2 | 1018.473198 | 0.778811 | 0.127433 | 0.000000 | 0.000000 |

Both complete samples report zero Video utilization for the player and device. The pasted log is incomplete and does not establish the playback state during these specific intervals. The preceding recording was confirmed to show active playback. Together these observations support investigating software fallback. They do not identify the active libmpv decoder or establish zero-copy interoperability.

The current source requests `hwdec=vaapi` and displays the observed decoder
during playback. The Flatpak explicitly enables libmpv's Wayland VA-API backend.
This lets libmpv create a VA display from the native Wayland display supplied
by the renderer. The DRM backend expects a separate native DRM resource.

## Confirmed hardware decoding

On 11 December 2026, the Secureblue maintainer reported that the tested HEVC
Main 10 clip showed **VA-API decoding**. A 5.682-second `intel_gpu_top`
screencast showed device Video activity with the player listed. The pasted
JSON contained two complete samples for the same `player` process.

| Sample | Duration (ms) | Device Render/3D | Device Video | Player Video |
| --- | ---: | ---: | ---: | ---: |
| 1 | 1022.44 | 13.12% | 1.91% | 3.79% |
| 2 | 1024.82 | 10.76% | 1.91% | 3.83% |

These are separate device-wide and per-client counters as reported by
`intel_gpu_top`. Combined with the libmpv decoder label, the per-client
Video readings meet the T156 playback check. The comparison covers one
host and one clip. GPU-surface transfer and zero-copy verification remain open.

## Reproduction commands

```sh
lspci -nnk | grep -A 3 -E 'VGA|Display|3D'
echo "$XDG_SESSION_TYPE"
vainfo
ls -l /dev/dri
flatpak --gl-drivers
flatpak list --runtime | grep -E 'Platform\\.(GL|VAAPI)'
```

## Interpretation and limitations

The Meteor Lake host and Flatpak runtime support VA-API, and the follow-up
confirms the installed player used hardware decoding for the tested HEVC
clip. AV1 playback, higher-resolution throughput, controlled software
fallback, and zero-copy verification remain open.
