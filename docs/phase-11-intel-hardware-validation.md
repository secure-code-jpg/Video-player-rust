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
- **T156 — INCONCLUSIVE; not complete.** A maintainer-supplied `intel_gpu_top` screenshot shows the player as a GPU client but reports 0.00% Video engine activity and 13.03% Render/3D activity in one sample. Active playback and the `hwdec-current` value are not independently established by the screenshot. Repeat while playing a known HEVC Main10 sample and correlate with the decoder property.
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

The `player` process appears in the GPU client list. The values in the table are device-wide, not per-process percentages. This single sample is consistent with software decoding if the video was actively playing, but does not establish the decoder used, whether playback was active at capture time, or sustained engine utilization. GPU hardware decoding in the player remains unverified.

Earlier maintainer-supplied diagnostics also showed that the standalone Flatpak VaInfo 26.08 utility successfully initialized Intel iHD 26.3.5 and advertised HEVC Main10 and AV1 Profile 0 decoding. A separate host FFmpeg test using VA-API decoded a 1920×1080 HEVC Main10 sample for 20 seconds, outputting 480 frames with zero decode errors and exit code 0. These tests establish host decoding and standalone runtime driver functionality, not the application's actual decoder selection.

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

The results establish that this Meteor Lake host has a functioning Intel VA-API driver and advertises HEVC Main10 and AV1 hardware decode profiles. They do not establish that the sandboxed player uses those profiles, that decoded surfaces remain GPU-resident, or that a given playback session is using hardware decoding. Do not claim hardware playback or zero-copy from `vainfo` alone.
