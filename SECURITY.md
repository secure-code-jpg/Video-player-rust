# Security architecture

The launcher is the trusted process. It calls the FileChooser portal, validates local file URIs, opens authorized files read-only, and transfers only approved descriptors. It supervises the player in a nested Flatpak sandbox. The player reuses that sandbox when replacing media.

For file-manager launches, Flatpak forwards one local path per window through
the document portal. The launcher opens it with the same regular-file and
read-only checks as a chooser selection. It sends the descriptor only after
the worker reports Ready. The worker never receives the path as an argument.

The player handles untrusted media and subtitles through libmpv. It receives narrowly scoped IPC, display, audio and rendering access. Its intended policy excludes networking, unrestricted filesystem and D-Bus access, user scripts, plugins and persistent playback state.

Release requires installed tests of write isolation, effective permissions
and cleanup after worker failure. The [security report](docs/installed-security-verification.md) records the
tested bundle, runtime, isolation checks and open release checks for `a2e65ab`.
The worker sandbox could record a synthetic PulseAudio monitor. Treat the sound
socket as potentially granting capture access. See [THREAT_MODEL.md](THREAT_MODEL.md)
for the trust boundaries and residual risks.

## Resource ownership

- The launcher owns the read-only file and control descriptors it opens. Forwarding gives the worker its own descriptors. The launcher closes its copies once forwarding succeeds or when startup fails.
- The worker owns each received descriptor and gives libmpv an internally generated `fd://` URI. Video, audio and subtitle descriptors stay open through the asynchronous command reply and, if accepted, until libmpv has finished with the source. A video replacement retains the previous descriptor until libmpv reports the end of that file.
- The player owns the libmpv client and render context. Disable callbacks and free the render context on the rendering thread before destroying the client.
- Create and destroy OpenGL resources on the rendering thread with the appropriate context current. The worker process owns all playback and rendering resources for its window.

Before initializing playback or sending Ready, the worker sets both Linux
`RLIMIT_DATA` limits to at most 2 GiB and retains any lower inherited limit.
Startup fails if either resource-limit syscall fails. The kernel rejects new
heap growth and private writable mappings above the ceiling. Shared mappings
and GPU device allocations are outside this data limit. Total resident memory
and GPU memory can therefore exceed it.
[Linux resource limits](https://man7.org/linux/man-pages/man2/getrlimit.2.html)

## Control socket

The launcher passes the worker one connected Unix sequenced-packet socket. It expects a versioned `Ready` packet during startup. Both endpoints have two-second send and receive deadlines. A full queue or idle receive returns a bounded error.

The receiver checks message direction and accepts file descriptors only with a video, audio or subtitle descriptor message sent by the launcher. Each accepted descriptor has close-on-exec set by the kernel and must be a readable, read-only regular file. Before Ready, the worker applies Landlock restrictions on writes, truncation, creation, deletion, renames, hard links and device ioctls. The Flatpak-provided DRM devices retain their write and ioctl access. `/dev/null` retains write access. Landlock ABI 5 or later is required and the worker exits if the kernel cannot enforce the policy.

On startup failure, the launcher closes the control socket and gives the worker time to exit. If the worker stays alive, the launcher asks the Flatpak portal to kill the process group. [Installed shutdown and isolation checks](https://github.com/secure-code-jpg/Video-player-rust/actions/runs/48524342170)

External subtitles have a 16 MiB size check at handoff and a four-file limit
per video. A separately authorized process can still modify a selected source
after handoff. The subtitle chooser checks extensions and the worker uses the
packaged FFmpeg demuxers to probe contents inside the sandbox. Implausible files
and malformed subtitle payloads remain part of the installed release security
checks. Demux buffer settings bound packet queues approximately, independently
of the worker data limit.

The launcher waits for Ready over a nonblocking socket and concurrently
watches the Flatpak portal's exit signal. It bounds the number of duplicate
requests it discards during a single chooser operation.
The worker treats a full response channel or a lost native event sequence as
a failure. This prevents continuing with ambiguous descriptor ownership.

The libmpv callbacks share a nonblocking event counter. Client-event
notifications also mark the native queue for draining so repaint-only
notifications can skip it. Callback removal is
synchronized by libmpv and happens before releasing the callback data. GL
calls require the original context and thread. The idle transition applies
libmpv's pending teardown through its skip-rendering mode, which releases
video resources without presenting another frame. The renderer is destroyed
before the core, and the core is joined before dropping descriptors still
referenced by it. If the owner thread or EGL context check fails at teardown,
the worker invalidates the paint target and leaves cleanup to process exit.
