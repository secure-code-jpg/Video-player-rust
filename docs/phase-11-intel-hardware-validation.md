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
- **T153 — PARTIAL; not complete.** The host DRM card and render nodes exist, and the application manifest requests `--device=dri`. This host-side listing does not prove that the running application worker can open the render node inside its sandbox. Verify from inside the actual app sandbox.
- **T156 — NOT TESTED by this report.** `vainfo` lists supported profiles; it does not prove that libmpv selected hardware decoding during playback. Confirm `hwdec-current` in the running player and correlate with `intel_gpu_top`.
- **T157 — NOT TESTED.** No evidence yet establishes zero-copy or direct GPU-surface interoperability.
- **T158 — NOT TESTED by this report.** A working fallback must be demonstrated by forcing/inducing a hardware-decoding failure and confirming playback continues in software mode.
- **T159 — NOT TESTED.** No comparative codec benchmark supplied.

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
