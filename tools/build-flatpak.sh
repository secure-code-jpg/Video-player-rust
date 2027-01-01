#!/usr/bin/env bash
set -euo pipefail

install=false
export_options=()
for argument in "$@"; do
    case "$argument" in
        --install) install=true ;;
        --secureblue) export_options=(--disable-sandbox) ;;
        -h|--help)
            printf '%s\n' 'Usage: tools/build-flatpak.sh [--secureblue] [--install]' \
                'Build video-player.flatpak from the current checkout.' \
                'Use --secureblue for the icon-validator export workaround.' \
                'Use --install to replace the user installation after a successful build.' \
                'Set FLATPAK_BUILD_JOBS to override the default of 2 jobs.'
            exit 0
            ;;
        *)
            printf 'Unknown option %s. See --help.\n' "$argument" >&2
            exit 2
            ;;
    esac
done

jobs=${FLATPAK_BUILD_JOBS:-2}
if [[ ! "$jobs" =~ ^[1-9][0-9]*$ ]]; then
    printf '%s\n' 'FLATPAK_BUILD_JOBS must be a positive integer.' >&2
    exit 2
fi

for command in flatpak flatpak-builder flock python3; do
    if ! command -v "$command" >/dev/null; then
        printf 'Install %s before building the Flatpak.\n' "$command" >&2
        exit 1
    fi
done

cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
app=io.github.secure_code_jpg.VideoPlayer
work=.flatpak-build
mkdir -p -- "$work"
exec 9>"$work/build.lock"
if ! flock -n 9; then
    printf '%s\n' 'Another Flatpak build is already running in this checkout.' >&2
    exit 1
fi

python3 -I tools/cargo-sources.py
flatpak-builder --user --install-deps-from=flathub --force-clean --jobs="$jobs" \
    "$work/app" "flatpak/$app.json"
flatpak build-export "${export_options[@]}" '--exclude=/lib/debug/*' \
    '--include=/lib/debug/app' "$work/repo" "$work/app"

bundle_dir=$(mktemp -d "$work/bundle.XXXXXX")
trap 'rm -rf -- "$bundle_dir"' EXIT
flatpak build-bundle "$work/repo" "$bundle_dir/video-player.flatpak" "$app"
mv -fT -- "$bundle_dir/video-player.flatpak" video-player.flatpak
printf 'Built %s/video-player.flatpak\n' "$PWD"

if "$install"; then
    flatpak install --user --reinstall --noninteractive ./video-player.flatpak
fi
