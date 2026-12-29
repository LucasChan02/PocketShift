#!/usr/bin/env bash
# Builds dist/PocketShift-linux-x64.tar.gz.
#
#   packaging/linux/package.sh <ffmpeg-dist> [output-dir]
#
# SKIP_BUILD=1 packages what is already in BIN_DIR (default target/release).
set -euo pipefail

ffmpeg_dist="$(cd "${1:?usage: package.sh <ffmpeg-dist> [output-dir]}" && pwd)"
out="${2:-dist}"
root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"
mkdir -p "$out"
out="$(cd "$out" && pwd)"

if [[ -z "${SKIP_BUILD:-}" ]]; then
    cargo build --release --locked -p pocketshift-gui -p pocketshift-cli
fi
bin_dir="${BIN_DIR:-${CARGO_TARGET_DIR:-$root/target}/release}"

stage="$out/stage"
app="$stage/PocketShift"
rm -rf "$stage"
mkdir -p "$app/bin" "$app/fonts"
install -m 644 vendor/fonts/NotoSansCJK-Medium.ttc "$app/fonts/"
install -m 755 "$bin_dir/PocketShift" "$bin_dir/pocketshift-cli" "$app/"
install -m 755 "$ffmpeg_dist/bin/ffmpeg" "$ffmpeg_dist/bin/ffprobe" "$app/bin/"
install -m 644 packaging/linux/pocketshift.desktop "$app/pocketshift.desktop"
install -m 644 packaging/icons/pocketshift-256.png "$app/pocketshift.png"
install -m 644 README.md "$app/README.md"
bash packaging/collect-licenses.sh "$ffmpeg_dist" "$app/LICENSES"

tar -czf "$out/PocketShift-linux-x64.tar.gz" -C "$stage" PocketShift
ls -l "$out/PocketShift-linux-x64.tar.gz"
