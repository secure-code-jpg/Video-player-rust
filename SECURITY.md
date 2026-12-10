# Security architecture

The launcher is the trusted process. It will call the FileChooser portal, validate local file URIs, open authorized files read-only, and transfer only approved descriptors. It will supervise the player and create a fresh Flatpak sub-sandbox for each video.

The player handles untrusted media and subtitles through libmpv. It will receive narrowly scoped IPC, display, audio and rendering access. Its intended policy excludes networking, unrestricted filesystem and D-Bus access, user scripts, plugins and persistent playback state.

Release requires tests of the installed Flatpak, including descriptor write isolation, sandbox permissions and cleanup after worker failure. See [THREAT_MODEL.md](THREAT_MODEL.md) for the trust boundaries and residual risks.

## Resource ownership

- The launcher owns the read-only file and control descriptors it opens. Forwarding gives the worker its own descriptors. The launcher closes its copies once forwarding succeeds or when startup fails.
- The worker owns each received descriptor and closes it on rejection or shutdown. When loading through libmpv's descriptor-closing interface, the worker transfers each descriptor once. Verify the failure-path ownership contract against the pinned libmpv release before implementing the transfer.
- The player owns the libmpv client and render context. Disable callbacks and free the render context on the rendering thread before destroying the client.
- Create and destroy OpenGL resources on the rendering thread with the appropriate context current. The worker process owns all playback and rendering resources for one video.

## Control socket

The launcher passes the worker one connected Unix sequenced-packet socket. It expects a versioned `Ready` packet during startup. Both endpoints have two-second send and receive deadlines. A full queue or idle receive returns a bounded error.

The receiver checks message direction and accepts file descriptors only with a subtitle-descriptor message sent by the launcher. Each accepted descriptor has close-on-exec set by the kernel and must be a readable, read-only regular file. The worker applies Landlock write and truncate restrictions before Ready. It allows writes to the Flatpak-provided DRM devices and `/dev/null`. Landlock ABI 3 or later is required and the worker exits if the kernel cannot enforce the policy. T112 tracks verification inside the installed Flatpak.

On startup failure, the launcher closes the control socket and gives the worker time to exit. If the worker stays alive, the launcher asks the Flatpak portal to kill the process group. [Installed shutdown and isolation checks](https://github.com/secure-code-jpg/Video-player-rust/actions/runs/48524342170)
