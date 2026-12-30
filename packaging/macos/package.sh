#!/usr/bin/env bash
# Builds dist/PortableShift-macos-arm64.dmg.
#
#   packaging/macos/package.sh <ffmpeg-dist> [output-dir]
#
# SKIP_BUILD=1 packages what is already in BIN_DIR (default target/release).
set -euo pipefail

ffmpeg_dist="$(cd "${1:?usage: package.sh <ffmpeg-dist> [output-dir]}" && pwd)"
out="${2:-dist}"
root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
# shellcheck source=target.env
source packaging/macos/target.env
export MACOSX_DEPLOYMENT_TARGET

if [[ -z "${SKIP_BUILD:-}" ]]; then
    cargo build --release -p portableshift-gui -p portableshift-cli
fi
bin_dir="${BIN_DIR:-${CARGO_TARGET_DIR:-$root/target}/release}"
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)"
[[ -n "$version" ]] || { echo "no version in Cargo.toml" >&2; exit 1; }

stage="$out/stage"
app="$stage/PortableShift.app"
contents="$app/Contents"
rm -rf "$stage"
mkdir -p "$contents/MacOS" "$contents/Resources/bin" "$contents/Resources/fonts"
install -m 644 vendor/fonts/*.ttc vendor/fonts/*.otf "$contents/Resources/fonts/"

sed -e "s/@VERSION@/$version/g" -e "s/@MINOS@/$MACOSX_DEPLOYMENT_TARGET/g" \
    packaging/macos/Info.plist.in > "$contents/Info.plist"
plutil -lint "$contents/Info.plist"

iconset="$(mktemp -d)/AppIcon.iconset"
mkdir "$iconset"
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" packaging/icons/portableshift-1024.png \
        --out "$iconset/icon_${size}x${size}.png" > /dev/null
    sips -z $((size * 2)) $((size * 2)) packaging/icons/portableshift-1024.png \
        --out "$iconset/icon_${size}x${size}@2x.png" > /dev/null
done
iconutil -c icns "$iconset" -o "$contents/Resources/AppIcon.icns"

install -m 755 "$bin_dir/PortableShift" "$bin_dir/portableshift-cli" "$contents/MacOS/"
install -m 755 "$ffmpeg_dist/bin/ffmpeg" "$ffmpeg_dist/bin/ffprobe" "$contents/Resources/bin/"
bash packaging/collect-licenses.sh "$ffmpeg_dist" "$contents/Resources/LICENSES"

# Ad-hoc signatures, inner programs first; signing the bundle signs PortableShift.
for program in "$contents/Resources/bin/ffmpeg" "$contents/Resources/bin/ffprobe" \
    "$contents/MacOS/portableshift-cli"; do
    codesign --force --sign - "$program"
done
codesign --force --sign - "$app"
codesign --verify --deep --strict --verbose=2 "$app"

dmg_root="$(mktemp -d)"
cp -R "$app" "$dmg_root/"
ln -s /Applications "$dmg_root/Applications"
cp README.md packaging/macos/READ-ME-FIRST.txt "$dmg_root/"
dmg="$out/PortableShift-macos-arm64.dmg"
# hdiutil occasionally reports "Resource busy" on CI machines.
for attempt in 1 2 3; do
    hdiutil create -volname PortableShift -srcfolder "$dmg_root" -fs HFS+ -format UDZO -ov "$dmg" && break
    ((attempt < 3)) || exit 1
    sleep 10
done
hdiutil verify "$dmg"
ls -l "$dmg"
