# Security architecture

The launcher is the trusted process. It will call the FileChooser portal, validate local file URIs, open authorized files read-only, and transfer only approved descriptors. It will supervise the player and create a fresh Flatpak sub-sandbox for each video.

The player handles untrusted media and subtitles through libmpv. It will receive narrowly scoped IPC, display, audio and rendering access. Its intended policy excludes networking, unrestricted filesystem and D-Bus access, user scripts, plugins and persistent playback state.

Release requires tests of the installed Flatpak, including descriptor write isolation, sandbox permissions and cleanup after worker failure. See [THREAT_MODEL.md](THREAT_MODEL.md) for the trust boundaries and residual risks.

## Resource ownership

- The launcher owns the read-only file and control descriptors it opens. Forwarding gives the worker its own descriptors. The launcher closes its copies once forwarding succeeds or when startup fails.
- The worker owns each received descriptor and closes it on rejection or shutdown. When loading through libmpv's descriptor-closing interface, the worker transfers each descriptor once. Verify the failure-path ownership contract against the pinned libmpv release before implementing the transfer.
- The player owns the libmpv client and render context. Disable callbacks and free the render context on the rendering thread before destroying the client.
- Create and destroy OpenGL resources on the rendering thread with the appropriate context current. The worker process owns all playback and rendering resources for one video.
