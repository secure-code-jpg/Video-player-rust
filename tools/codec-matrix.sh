#!/bin/sh
set -eu

destination=$1

encode() {
    ffmpeg -nostdin -hide_banner -loglevel error "$@"
}

encode -f lavfi -i color=size=64x64:rate=5 -t 1 \
    -c:v libx265 -x265-params pools=1:frame-threads=1:log-level=error "$destination/hevc.mkv"
encode -f lavfi -i color=size=64x64:rate=5 -t 1 -c:v libaom-av1 \
    -cpu-used 8 -threads 1 "$destination/av1.mkv"
for pair in aac:aac mp3:libmp3lame opus:libopus flac:flac ac3:ac3; do
    name=${pair%:*}
    encoder=${pair#*:}
    encode -f lavfi -i sine=frequency=440:sample_rate=48000 -t 1 \
        -c:a "$encoder" "$destination/$name.mkv"
done
for codec in hevc av1 aac mp3 opus flac ac3; do
    encode -i "$destination/$codec.mkv" -c copy -strict experimental "$destination/$codec.mp4"
done
encode -f lavfi -i color=size=64x64:rate=5 -t 1 -c:v libx264 "$destination/disallowed-h264.mkv"
encode -f lavfi -i sine=frequency=440:sample_rate=48000 -t 1 \
    -c:a aac -f adts "$destination/disallowed-container.mkv"
