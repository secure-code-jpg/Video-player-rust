# Threat model

| Component or input | Trust and responsibility |
| --- | --- |
| Launcher | Trusted to authorize file selection, validate URIs, open descriptors read-only, and supervise workers |
| Flatpak, kernel and desktop portal | Trusted to enforce process permissions and mediate file selection |
| Player and media libraries | Treat the player as compromised after it receives untrusted input |
| Media, subtitles and worker IPC | Untrusted input, with fixed message types, bounded reads and no arbitrary playback commands |
| Graphics, display and audio interfaces | Required worker access that exposes driver and protocol attack surface |

Protect user files, privacy and system availability. Validate each descriptor at the receiving boundary. Test that the worker cannot reopen media for writing, obtain unrelated host files, use network access or reach unrestricted D-Bus services. Verify cleanup on normal exit and failure.

## Residual risks

- **Worker reuse.** The [installed tests](docs/installed-security-verification.md)
  observed the same worker PID across video replacement and failed loads. The
  player released old media descriptors. A compromised worker could still keep
  data or affect later selections. Close the whole app and relaunch it to start
  a new worker when moving between trust domains.
- **Audio capture.** A probe in the nested sandbox read the monitor of a private
  PulseAudio null sink. The sound permission can allow recording, even when
  the player only requests playback. Available sources and recording controls
  depend on the desktop audio server. No physical microphone was tested.
- **Shared interfaces.** A compromised worker can draw deceptive controls and
  interact with the display, audio server and graphics drivers. The 2 GiB data
  limit leaves shared mappings and GPU allocations outside the ceiling.
