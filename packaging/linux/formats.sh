#!/usr/bin/env bash
# Builds the .deb, .rpm and AppImage from an unpacked Linux tarball.
#
#   packaging/linux/formats.sh <PocketShift-folder> [output-dir]
#
# Needs dpkg-deb, rpmbuild and curl.
set -euo pipefail

app="$(cd "${1:?usage: formats.sh <PocketShift-folder> [output-dir]}" && pwd)"
out="${2:-dist}"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
cd "$(dirname "$0")/../.."
# shellcheck source=layout.sh
source packaging/linux/layout.sh

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# --- Debian and Ubuntu -------------------------------------------------------

deb="$work/deb"
layout "$app" "$deb/usr" pocketshift
mkdir "$deb/DEBIAN"
cat > "$deb/DEBIAN/control" << EOF
Package: pocketshift
Version: $version
Section: video
Priority: optional
Architecture: amd64
Maintainer: LucasChan02 <LucasChan02@users.noreply.github.com>
Installed-Size: $(du -sk "$deb/usr" | cut -f 1)
Depends: libc6 (>= 2.35), libgcc-s1, fontconfig, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libx11-6, libx11-xcb1, libxcursor1, libxi6
Recommends: libegl1, libgl1, libwayland-egl1, libdbus-1-3, xdg-desktop-portal, xdg-utils
Homepage: https://github.com/LucasChan02/PocketShift
Description: Convert video and music for the PlayStation Portable
 A desktop app and command-line program with their own FFmpeg and a font for
 Chinese, Japanese and Korean subtitles.
EOF
dpkg-deb --root-owner-group -Zxz --build "$deb" "$out/PocketShift-linux-x64.deb"

# --- Fedora and openSUSE -----------------------------------------------------

layout "$app" "$work/rpm-root/usr" pocketshift
rpmbuild -bb \
    --define "_topdir $work/rpm" \
    --define "package_version $version" \
    --define "stageroot $work/rpm-root" \
    packaging/linux/pocketshift.spec
cp "$work"/rpm/RPMS/x86_64/pocketshift-*.rpm "$out/PocketShift-linux-x64.rpm"

# --- AppImage ----------------------------------------------------------------

# fetch <file> <url> <sha256>
fetch() {
    curl -fsSL --retry 3 --retry-delay 5 -o "$1" "$2"
    echo "$3  $1" | sha256sum -c --quiet
}
fetch "$work/appimagetool" \
    https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage \
    ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
fetch "$work/runtime" \
    https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64 \
    2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
chmod +x "$work/appimagetool"

appdir="$work/PocketShift.AppDir"
layout "$app" "$appdir/usr" pocketshift
cp "$appdir/usr/share/applications/pocketshift.desktop" "$appdir/"
cp packaging/icons/pocketshift-256.png "$appdir/pocketshift.png"
ln -s pocketshift.png "$appdir/.DirIcon"
install -m 755 packaging/linux/AppRun "$appdir/AppRun"
# Extract-and-run, so that building needs no FUSE.
APPIMAGE_EXTRACT_AND_RUN=1 ARCH=x86_64 "$work/appimagetool" --no-appstream \
    --runtime-file "$work/runtime" "$appdir" "$out/PocketShift-linux-x64.AppImage"

ls -l "$out"
