#!/usr/bin/env bash
# Builds dist/PortableShift-linux-x64.tar.gz.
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
    cargo build --release -p portableshift-gui -p portableshift-cli
fi
bin_dir="${BIN_DIR:-${CARGO_TARGET_DIR:-$root/target}/release}"

stage="$out/stage"
app="$stage/PortableShift"
rm -rf "$stage"
mkdir -p "$app/bin" "$app/fonts"
install -m 644 vendor/fonts/*.ttc vendor/fonts/*.otf "$app/fonts/"
install -m 755 "$bin_dir/PortableShift" "$bin_dir/portableshift-cli" "$app/"
install -m 755 "$ffmpeg_dist/bin/ffmpeg" "$ffmpeg_dist/bin/ffprobe" "$app/bin/"
install -m 644 packaging/linux/portableshift.desktop "$app/portableshift.desktop"
install -m 644 packaging/icons/portableshift-256.png "$app/portableshift.png"
install -m 644 README.md "$app/README.md"
bash packaging/collect-licenses.sh "$ffmpeg_dist" "$app/LICENSES"

tar -czf "$out/PortableShift-linux-x64.tar.gz" -C "$stage" PortableShift
ls -l "$out/PortableShift-linux-x64.tar.gz"
