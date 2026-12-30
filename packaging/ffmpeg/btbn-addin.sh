#!/bin/bash
# BtbN "addin", copied to addins/portableshift.sh of the pinned checkout. It is
# sourced by generate.sh and build.sh after the variant.

FF_CONFIGURE="$FF_CONFIGURE --disable-ffplay"

# Some libraries are C++. In BtbN's full set other .pc files pull in libstdc++;
# name it here because most of those libraries are trimmed away.
FF_LIBS="${FF_LIBS:-} -lstdc++"

# Ship the two programs only.
package_variant() {
    mkdir -p "$2/bin"
    cp "$1"/bin/ffmpeg* "$1"/bin/ffprobe* "$2/bin/"
}
