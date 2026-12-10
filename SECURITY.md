# Security architecture

The launcher is the trusted process. It will call the FileChooser portal, validate local file URIs, open authorized files read-only, and transfer only approved descriptors. It will supervise the player and create a fresh Flatpak sub-sandbox for each video.

The player handles untrusted media and subtitles through libmpv. It will receive narrowly scoped IPC, display, audio and rendering access. Its intended policy excludes networking, unrestricted filesystem and D-Bus access, user scripts, plugins and persistent playback state.

Release requires tests of the installed Flatpak, including descriptor write isolation, sandbox permissions and cleanup after worker failure. See [THREAT_MODEL.md](THREAT_MODEL.md) for the trust boundaries and residual risks.
