#!/usr/bin/env bash
# Runs a packaged pocketshift-cli: it must find the FFmpeg bundled with it and
# convert a video (with a subtitle file) and a song.
#
#   packaging/smoke-test.sh <pocketshift-cli> <expected end of the ffmpeg path>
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
    fail "the bundled FFmpeg lacks a feature"
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cd "$work"

"$ffmpeg" -nostdin -v error -f lavfi -i testsrc2=size=640x360:rate=30:duration=1 \
    -f lavfi -i sine=sample_rate=48000:duration=1 -c:v libx264 -c:a aac clip.mkv
printf '1\n00:00:00,000 --> 00:00:01,000\nPocketShift\n' > clip.srt
"$ffmpeg" -nostdin -v error -f lavfi -i sine=sample_rate=48000:duration=1 tone.flac

"$cli" convert clip.mkv tone.flac -o out -q compact
find out -type f
for pattern in '*.mp4' '*.thm' '*.mp3'; do
    [[ -n "$(find out -type f -iname "$pattern")" ]] || fail "no $pattern was written"
done
echo "smoke test OK"
