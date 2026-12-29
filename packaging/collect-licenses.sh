#!/usr/bin/env bash
# Fills a package's LICENSES folder (Linux and macOS; package.ps1 does the same
# on Windows).
#
#   packaging/collect-licenses.sh <ffmpeg-dist> <destination>
set -euo pipefail

ffmpeg_dist="${1:?usage: collect-licenses.sh <ffmpeg-dist> <destination>}"
dest="${2:?usage: collect-licenses.sh <ffmpeg-dist> <destination>}"
root="$(cd "$(dirname "$0")/.." && pwd)"

mkdir -p "$dest"
cp "$root"/design/*.txt "$root/design/NOTICE.md" "$dest/"
cp "$root/vendor/fonts/NotoSansCJK-OFL.txt" "$dest/"
cp "$ffmpeg_dist/licenses/COPYING.GPLv3" "$dest/FFmpeg-COPYING.GPLv3.txt"
cp "$ffmpeg_dist/licenses/LICENSE.md" "$dest/FFmpeg-LICENSE.md"
{
    cat "$ffmpeg_dist/SOURCE.txt"
    echo
    "$ffmpeg_dist/bin/ffmpeg" -hide_banner -version
    echo
    "$ffmpeg_dist/bin/ffmpeg" -hide_banner -buildconf
} > "$dest/FFMPEG-BUILD.txt"
