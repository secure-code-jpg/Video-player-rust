#!/bin/bash
set -euo pipefail
app=io.github.secure_code_jpg.VideoPlayer
dbus-update-activation-environment XDG_RUNTIME_DIR WAYLAND_DISPLAY
flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
flatpak install --noninteractive --user -y --no-related flathub org.freedesktop.Platform/x86_64/26.08 org.freedesktop.Platform.GL.default/x86_64/26.08
flatpak install --noninteractive --user --no-related --bundle "$RUNNER_TEMP/video-player.flatpak"
flatpak list --user --columns=ref,active
flatpak info --user --show-permissions "$app//master"
flatpak info --user --show-commit "$app//master"
flatpak info --user --show-commit org.freedesktop.Platform//26.08
gdbus call --session --dest org.freedesktop.portal.Flatpak --object-path /org/freedesktop/portal/Flatpak --method org.freedesktop.DBus.Properties.GetAll org.freedesktop.portal.Flatpak
weston --backend=headless --renderer=pixman --shell=kiosk-shell.so --socket="$WAYLAND_DISPLAY" --idle-time=0 --log="$RUNNER_TEMP/weston.log" &
ws=$!
pulseaudio --daemonize=no --exit-idle-time=-1 -n -L 'module-null-sink sink_name=fixture' -L module-native-protocol-unix &
pa=$!
trap 'kill -TERM "$ws" "$pa" 2>/dev/null || true' EXIT
dir="$RUNNER_TEMP/synthetic"
mkdir "$dir"
ffmpeg -nostdin -loglevel error -f lavfi -i testsrc2=size=320x180:rate=12 -t 25 -c:v libx264 -preset ultrafast "$dir/a.mp4"
cp "$dir/a.mp4" "$dir/b.mp4"
ffmpeg -nostdin -loglevel error -f lavfi -i anullsrc -t 20 -c:a libmp3lame "$dir/audio.mp3"
printf '1\n00:00:00,000 --> 00:00:05,000\nHello\n' > "$dir/cue.srt"
printf 'invalid synthetic media\n' > "$dir/bad.mp4"
test -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" || { cat "$RUNNER_TEMP/weston.log"; exit 1; }
pactl list sources short
status=0
timeout 90 python3 -u tools/installed-cycles.py playback || status=1
timeout 90 python3 -u tools/installed-cycles.py crash || status=1
timeout 45 bash tools/write-fixture.sh || status=1
exit "$status"
