# Sourced by the package scripts, which run from the repository root.
# shellcheck shell=bash
umask 022

version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)"
[[ -n "$version" ]] || { echo "no version in Cargo.toml" >&2; exit 1; }

# layout <PocketShift-folder> <prefix> <desktop-id>
#
# Puts the unpacked tarball under <prefix> with its command links, menu entry
# and icons. The programs stay together so that they find their own FFmpeg.
layout() {
    local app="$1" prefix="$2" id="$3" size
    mkdir -p "$prefix/lib" "$prefix/bin" "$prefix/share/applications"
    cp -a "$app" "$prefix/lib/pocketshift"
    rm "$prefix/lib/pocketshift/pocketshift.desktop" "$prefix/lib/pocketshift/pocketshift.png"
    ln -s ../lib/pocketshift/PocketShift "$prefix/bin/PocketShift"
    ln -s ../lib/pocketshift/pocketshift-cli "$prefix/bin/pocketshift-cli"
    sed -e '/^#/d' -e "s/^Icon=.*/Icon=$id/" packaging/linux/pocketshift.desktop \
        > "$prefix/share/applications/$id.desktop"
    for size in 16 32 48 64 128 256 512; do
        install -D -m 644 "packaging/icons/pocketshift-$size.png" \
            "$prefix/share/icons/hicolor/${size}x${size}/apps/$id.png"
    done
}
