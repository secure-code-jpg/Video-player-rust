"""Run only on this workflow's disposable machine, with synthetic fixtures."""
import hashlib
import os
from pathlib import Path
import signal
import socket
import struct
import subprocess as sp
import sys
import time

APP = "io.github.secure_code_jpg.VideoPlayer"
COMMIT = "7370465ff9514625b87dc720b27034545e9f3a60ef9e822340566a94c8d75a98"
RUN = ["flatpak", "run", "--user"]
WORKER = [*RUN, "--command=flatpak-spawn", APP + "//master",
          "--sandbox", "--no-network", "--watch-bus", "--clear-env", "--directory=/",
          "--sandbox-flag=share-display", "--sandbox-flag=share-sound", "--sandbox-flag=share-gpu",
          "--env=LANG=C.UTF-8", "--env=WAYLAND_DISPLAY=" + os.environ["WAYLAND_DISPLAY"],
          "/app/bin/player"]
MEDIA = Path(os.environ["RUNNER_TEMP"]) / "synthetic"
assert sp.check_output(["flatpak", "info", "--user", "--show-commit", APP+"//master"], text=True).strip() == COMMIT
assert os.environ.get("GITHUB_ACTIONS") == "true" and os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted"


def processes():
    # Match the exact installed binary, not an arbitrary desktop process name.
    found = []
    for proc in Path("/proc").glob("[0-9]*"):
        try:
            if (proc / "comm").read_text().strip() != "player" or proc.stat().st_uid != os.getuid():
                continue
            if (proc / "exe").samefile(binary):
                found.append(proc)
        except FileNotFoundError:
            continue
    return found


def until(predicate, what):
    end = time.monotonic() + 8
    while time.monotonic() < end:
        if result := predicate():
            return result
        time.sleep(0.05)
    raise RuntimeError("timeout waiting for " + what)


def send(control, name, opcode):
    with (MEDIA/name).open("rb") as f:
        assert control.sendmsg([bytes([1, opcode])], [
            (socket.SOL_SOCKET, socket.SCM_RIGHTS, struct.pack("i", f.fileno()))
        ]) == 2


def files(proc):
    result = set()
    for fd in (proc/"fd").iterdir():
        try:
            name = fd.readlink()
            if name.parent != MEDIA:
                continue
            raw = (proc/"fdinfo"/fd.name).read_text().split("flags:")[1].split()[0]
            flags = int(raw, 8)
            assert flags & os.O_ACCMODE == os.O_RDONLY and flags & os.O_CLOEXEC, (name, raw)
            result.add(name.name)
        except FileNotFoundError:
            continue
    return result


def cycle(i):
    assert not processes()
    a, b = socket.socketpair(socket.AF_UNIX, socket.SOCK_SEQPACKET)
    with a, b, sp.Popen(WORKER, stdin=b) as child:
        b.close()
        a.settimeout(12)
        try:
            ready = a.recv(4096)
            assert ready == bytes([1, 1]), ready
            proc, = until(processes, "worker")
            limit = next(x for x in (proc/"limits").read_text().splitlines() if x.startswith("Max data size"))
            assert limit.split()[3:5] == ["2147483648"] * 2, limit
            assert "NoNewPrivs:\t1" in (proc/"status").read_text()
            print("Ready", i, proc.name, limit)
            for name, opcode, expected in [
                ("a.mp4", 10, {"a.mp4"}),
                ("cue.srt", 5, {"a.mp4", "cue.srt"}),
                ("audio.mp3", 12, {"a.mp4", "cue.srt", "audio.mp3"}),
                ("b.mp4", 10, {"b.mp4"}),
                ("bad.mp4", 10, set()),
                ("a.mp4", 10, {"a.mp4"}),
            ]:
                send(a, name, opcode)
                until(lambda: files(proc) == expected, name)
                time.sleep(0.7)
                actual = files(proc)
                assert actual == expected, (actual, expected)
                print("PASS retained read-only CLOEXEC files", name, sorted(actual))
            a.send(bytes([1, 7]))
            assert child.wait(10) == 0
            print("PASS shutdown", i)
        finally:
            a.close()
            if child.poll() is None:
                child.wait(12)
    until(lambda: not processes(), "worker cleanup")


def crash(i):
    assert not processes()
    with sp.Popen([*RUN, APP+"//master"]) as launcher:
        try:
            proc, = until(processes, "supervised worker")
            with os.fdopen(os.pidfd_open(int(proc.name)), "rb", buffering=0) as pid:
                # The launcher's startup timeout is 10 seconds. Only target this session.
                time.sleep(11)
                assert processes() == [proc] and launcher.poll() is None
                signal.pidfd_send_signal(pid.fileno(), signal.SIGKILL)
                rc = launcher.wait(12)
                assert rc == 1, rc
                print("PASS launcher reported a crashed worker", i, proc.name, rc)
        finally:
            if launcher.poll() is None:
                launcher.terminate()
                launcher.wait(8)
    until(lambda: not processes(), "worker cleanup")


def digest():
    return {f.name: hashlib.sha256(f.read_bytes()).digest() for f in MEDIA.iterdir()}


binary = Path(sp.check_output(["flatpak", "info", "--user", "--show-location", APP+"//master"], text=True).strip())/"files/bin/player"
initial = digest()
for i in range(3):
    (crash if sys.argv[1] == "crash" else cycle)(i)
assert initial == digest()
print("PASS no fixture changed")
