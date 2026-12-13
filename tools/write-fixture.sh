#!/bin/bash
set -euo pipefail
app=io.github.secure_code_jpg.VideoPlayer
fixture="$RUNNER_TEMP/policy"
mkdir -p "$fixture/files/bin" "$fixture/export"
cp "$(flatpak info --user --show-location "$app//master")/metadata" "$fixture/metadata"
cp "$RUNNER_TEMP/write-check" "$fixture/files/bin/launcher"
flatpak build-export "$RUNNER_TEMP/repo" "$fixture" policy
flatpak build-bundle "$RUNNER_TEMP/repo" "$RUNNER_TEMP/policy.flatpak" "$app" policy
flatpak install --noninteractive --user --no-related --bundle "$RUNNER_TEMP/policy.flatpak"
diff -u <(flatpak info --user --show-permissions "$app//master") <(flatpak info --user --show-permissions "$app//policy")
echo fixture > "$RUNNER_TEMP/fixture"
timeout 20 flatpak run --user --command=flatpak-spawn "$app//policy" \
    --sandbox --no-network --clear-env --watch-bus --directory=/ \
    --sandbox-flag=share-display --sandbox-flag=share-sound --sandbox-flag=share-gpu \
    --env=LANG=C.UTF-8 --env=WAYLAND_DISPLAY="$WAYLAND_DISPLAY" /app/bin/launcher < "$RUNNER_TEMP/fixture"
grep -Fx fixture "$RUNNER_TEMP/fixture"
