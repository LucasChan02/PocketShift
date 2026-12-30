#!/usr/bin/env bash
# Checks that an FFmpeg build has everything PortableShift uses, then runs short
# real encodes through it. Works on Linux, macOS and Windows (Git Bash).
#
#   packaging/ffmpeg/verify.sh <directory containing ffmpeg and ffprobe>
set -euo pipefail

bin="$(cd "${1:?usage: verify.sh <bin-dir>}" && pwd)"
ffmpeg="$bin/ffmpeg"
ffprobe="$bin/ffprobe"
if [[ -f "$bin/ffmpeg.exe" ]]; then
    ffmpeg="$bin/ffmpeg.exe"
    ffprobe="$bin/ffprobe.exe"
fi

"$ffmpeg" -hide_banner -version
"$ffprobe" -hide_banner -version | head -n 1

missing=()
require() { # <ffmpeg listing option> <name>...
    local listing name
    listing="$("$ffmpeg" -hide_banner "$1" | tr -d '\r')"
    for name in "${@:2}"; do
        awk -v name="$name" '$2 == name { found = 1 } END { exit !found }' <<< "$listing" ||
            missing+=("${1#-}:$name")
    done
}

require -encoders libx264 aac libfdk_aac libmp3lame mjpeg pcm_s16le
require -decoders libdav1d
require -muxers psp mp3 ipod wav image2 null
require -filters subtitles overlay zscale tonemap thumbnail bwdif scale pad crop fps cropdetect metadata \
    aresample apad atrim anullsrc

buildconf="$("$ffmpeg" -hide_banner -buildconf)"
for flag in --enable-gpl --enable-version3 --enable-nonfree --enable-libsoxr; do
    grep -q -- "$flag" <<< "$buildconf" || missing+=("configure:$flag")
done

if ((${#missing[@]})); then
    echo "missing from this FFmpeg build: ${missing[*]}" >&2
    exit 1
fi

# Short relative file names keep the filter arguments free of escaping.
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cd "$work"
run() { "$ffmpeg" -nostdin -hide_banner -loglevel error -y "$@"; }

printf '1\n00:00:00,000 --> 00:00:01,000\nPortableShift\n' > subs.srt

echo "PSP video: libx264 + libfdk_aac"
run -f lavfi -i testsrc2=size=640x360:rate=30:duration=1 \
    -f lavfi -i sine=sample_rate=48000:duration=1 \
    -vf "subtitles=filename=subs.srt,scale=480:270,pad=480:272:0:1,format=yuv420p" \
    -c:v libx264 -profile:v main -level:v 3.0 \
    -c:a libfdk_aac -profile:a aac_low -b:a 128k -movflags +faststart -f psp psp.mp4

echo "Audio: libmp3lame with soxr, native aac into ipod, wav"
run -f lavfi -i sine=sample_rate=48000:duration=1 \
    -af aresample=44100:resampler=soxr:precision=28 -c:a libmp3lame -b:a 192k -f mp3 tone.mp3
run -i tone.mp3 -c:a aac -b:a 128k -f ipod tone.m4a
run -f lavfi -i anullsrc=r=48000:cl=stereo -af apad,atrim=duration=1 -c:a pcm_s16le -f wav silence.wav

echo "Thumbnail and HDR tone mapping"
run -i psp.mp4 -vf thumbnail -an -frames:v 1 -c:v mjpeg -q:v 2 -f image2 thumb.jpg
run -f lavfi -i testsrc2=size=480x272:rate=30:duration=0.2 -vf \
    "setparams=color_primaries=bt2020:color_trc=smpte2084:colorspace=bt2020nc,zscale=t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,tonemap=tonemap=mobius:desat=2,zscale=t=bt709:p=bt709:m=170m:r=limited:dither=error_diffusion,format=yuv420p" \
    -an -f null -

report="$("$ffprobe" -v error -show_entries stream=codec_name,profile -of csv=p=0 psp.mp4 | tr -d '\r')"
echo "$report"
grep -q '^h264,Main' <<< "$report"
grep -q '^aac' <<< "$report"
test -s tone.mp3
test -s tone.m4a
test -s silence.wav
test -s thumb.jpg

echo "FFmpeg build OK"
