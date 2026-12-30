#!/usr/bin/env bash
# Runs a packaged portableshift-cli: it must find the FFmpeg bundled with it and
# convert a video (with a subtitle file), a song and the video's audio track.
#
#   packaging/smoke-test.sh <portableshift-cli> <expected end of the ffmpeg path>
set -euo pipefail

cli="$(cd "$(dirname "${1:?usage: smoke-test.sh <cli> <ffmpeg-path-suffix>}")" && pwd)/$(basename "$1")"
expected="${2:?usage: smoke-test.sh <cli> <ffmpeg-path-suffix>}"

fail() {
    echo "smoke test failed: $*" >&2
    exit 1
}

report="$("$cli" doctor | tr -d '\r')"
report="${report//\\//}" # Windows paths
echo "$report"
ffmpeg="$(sed -n 's/^ok  *ffmpeg: //p' <<< "$report")"
[[ "$ffmpeg" == *"$expected"* ]] ||
    fail "expected the bundled $expected, found '$ffmpeg'"
if grep -qE '^(absent|MISSING)' <<< "$report"; then
    fail "the package lacks an FFmpeg feature or a bundled font"
fi
# A sandboxed program reports a path that only it can see.
[[ -x "$ffmpeg" ]] || ffmpeg="${SMOKE_FFMPEG:?set it to an ffmpeg that makes the samples}"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cd "$work"

"$ffmpeg" -nostdin -v error -f lavfi -i testsrc2=size=640x360:rate=30:duration=1 \
    -f lavfi -i sine=sample_rate=48000:duration=1 -c:v libx264 -c:a aac clip.mkv
printf '1\n00:00:00,000 --> 00:00:01,000\nPortableShift \xe5\xad\x97\xe5\xb9\x95\n' > clip.srt
"$ffmpeg" -nostdin -v error -f lavfi -i sine=sample_rate=48000:duration=1 tone.flac

"$cli" convert -m video clip.mkv -o out -q compact
# Audio mode takes music files and the audio track of a video.
"$cli" convert -m audio tone.flac clip.mkv -o out -q compact
find out -type f
for file in VIDEO/clip.MP4 VIDEO/clip.THM MUSIC/tone.MP3 MUSIC/clip.MP3; do
    [[ -f "out/$file" ]] || fail "$file was not written"
done
[[ -z "$(find out -name '.portableshift-*')" ]] || fail "a working folder was left behind"
echo "smoke test OK"
