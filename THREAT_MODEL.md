# Threat model

| Component or input | Trust and responsibility |
| --- | --- |
| Launcher | Trusted to authorize file selection, validate URIs, open descriptors read-only, and supervise workers |
| Flatpak, kernel and desktop portal | Trusted to enforce process permissions and mediate file selection |
| Player and media libraries | Treat the player as compromised after it receives untrusted input |
| Media, subtitles and worker IPC | Untrusted input, with fixed message types, bounded reads and no arbitrary playback commands |
| Graphics, display and audio interfaces | Required worker access that exposes driver and protocol attack surface |

Protect user files, privacy and system availability. Validate each descriptor at the receiving boundary. The current player reuses its sandboxed worker across videos, which leaves a gap against the original fresh-worker design. If the worker is compromised by one file, its compromise can persist when a later file is selected in the same window. Resolve this difference before release. Test that the worker cannot reopen media for writing, obtain unrelated host files, use network access or reach unrestricted D-Bus services. Verify cleanup on normal exit and failure.

Residual risks include GPU driver vulnerabilities, resource exhaustion, possible recording via the PulseAudio socket, and deceptive controls drawn by a compromised player. The installed Flatpak must be tested before security claims are made.
