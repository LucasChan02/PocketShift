#!/usr/bin/env bash
# Builds a static, non-free FFmpeg on macOS from pinned sources. Every library
# is linked statically, so the two programs need only macOS itself and run from
# inside an app bundle.
#
#   packaging/ffmpeg/build-macos.sh <output-dir>
#
# Needs the Xcode command line tools and, from Homebrew:
#   autoconf automake cmake libtool meson ninja pkgconf
# Output: <output-dir>/bin/{ffmpeg,ffprobe}, licenses/, SOURCE.txt
set -euo pipefail

out="${1:?usage: build-macos.sh <output-dir>}"
here="$(cd "$(dirname "$0")" && pwd)"
# shellcheck source=recipe.env
source "$here/recipe.env"
# shellcheck source=../macos/target.env
source "$here/../macos/target.env"
export MACOSX_DEPLOYMENT_TARGET

# Releases are checked by SHA-256, Git sources by commit.
X264_COMMIT=0480cb05fa188d37ae87e8f4fd8f1aea3711f7ee
FDK_COMMIT=716f4394641d53f0d79c9ddac3fa93b03a49f278   # v2.0.3
ZIMG_COMMIT=f819b14e8f39d1282400b0d9543e8ef73c1b2bbd  # release-3.0.6
SOXR_COMMIT=945b592b70470e29f917f4de89b4281fbbd540c0  # 0.1.3
DAV1D_COMMIT=fea5342874fecce9020b0580073962b1e4999b15 # 1.6.0
LAME_URL=https://downloads.sourceforge.net/project/lame/lame/3.100/lame-3.100.tar.gz
LAME_SHA256=ddfe36cab873794038ae2c1210557ad34857a4b6bdc515785d1da9e175b1da1e
FREETYPE_URL=https://download.savannah.gnu.org/releases/freetype/freetype-2.15.0.tar.xz
FREETYPE_SHA256=93cd47eb719c325107f2d3cf087d06299e944c3b48a40b55537302304dea1dd5
FRIBIDI_URL=https://github.com/fribidi/fribidi/releases/download/v1.0.18/fribidi-1.0.18.tar.xz
FRIBIDI_SHA256=1de5e8073d035388b71d0b2d452b1da1f8caeea8a7702997b401fe1b6250727f
HARFBUZZ_URL=https://github.com/harfbuzz/harfbuzz/releases/download/15.2.0/harfbuzz-15.2.0.tar.xz
HARFBUZZ_SHA256=e2ec49090744383cdbe7df808c1cedaafba06a97be8dc4211fe546ba585f12cb
LIBASS_URL=https://github.com/libass/libass/releases/download/0.17.5/libass-0.17.5.tar.xz
LIBASS_SHA256=2dca25c0e0c837ddf00b52011b3f82cac1e4ddd3ad018227806b0c2288864acc

work="${FFMPEG_WORK_DIR:-$PWD/target/ffmpeg-build}"
prefix="$work/prefix"
rm -rf "$work/src" "$prefix"
mkdir -p "$work/src" "$prefix/lib/pkgconfig" "$out"
out="$(cd "$out" && pwd)"
jobs="$(sysctl -n hw.ncpu)"

# Look for libraries in our prefix only, never in Homebrew's.
export PKG_CONFIG_LIBDIR="$prefix/lib/pkgconfig"
unset PKG_CONFIG_PATH

fetch_git() { # <dir> <url> <commit>
    git init --quiet "$work/src/$1"
    git -C "$work/src/$1" fetch --quiet --depth 1 "$2" "$3"
    git -C "$work/src/$1" checkout --quiet FETCH_HEAD
}

fetch_tar() { # <dir> <url> <sha256>
    local file="$work/src/$1.tar"
    curl --fail --silent --show-error --location --retry 5 --retry-all-errors "$2" --output "$file"
    echo "$3  $file" | shasum -a 256 -c -
    mkdir "$work/src/$1"
    tar -xf "$file" -C "$work/src/$1" --strip-components 1
}

step() { echo "::group::$1"; cd "$work/src/$1"; }
done_step() { echo "::endgroup::"; }

meson_static() {
    meson setup build --prefix="$prefix" --libdir=lib --buildtype=release \
        --default-library=static --wrap-mode=nodownload "$@"
    meson install -C build
}

autotools_static() {
    ./configure --prefix="$prefix" --disable-shared --enable-static "$@"
    make -j"$jobs"
    make install
}

fetch_git x264 https://code.videolan.org/videolan/x264.git "$X264_COMMIT"
step x264
./configure --prefix="$prefix" --enable-static --enable-pic --disable-cli
make -j"$jobs"
make install
done_step

fetch_tar lame "$LAME_URL" "$LAME_SHA256"
step lame
# lame 3.100 predates Apple silicon, so name the build machine.
autotools_static --build=aarch64-apple-darwin --disable-frontend --disable-decoder
done_step

fetch_git fdk-aac https://github.com/mstorsjo/fdk-aac.git "$FDK_COMMIT"
step fdk-aac
./autogen.sh
autotools_static --disable-example
done_step

fetch_git zimg https://github.com/sekrit-twc/zimg.git "$ZIMG_COMMIT"
step zimg
./autogen.sh
autotools_static
done_step

fetch_git soxr https://github.com/chirlu/soxr.git "$SOXR_COMMIT"
step soxr
cmake -S . -B build -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$prefix" \
    -DCMAKE_INSTALL_LIBDIR=lib -DCMAKE_POLICY_VERSION_MINIMUM=3.5 \
    -DBUILD_SHARED_LIBS=OFF -DBUILD_TESTS=OFF -DBUILD_EXAMPLES=OFF \
    -DWITH_OPENMP=OFF -DWITH_LSR_BINDINGS=OFF -DWITH_AVFFT=OFF
ninja -C build install
done_step

fetch_git dav1d https://code.videolan.org/videolan/dav1d.git "$DAV1D_COMMIT"
step dav1d
meson_static -Denable_tools=false -Denable_tests=false
done_step

fetch_tar freetype "$FREETYPE_URL" "$FREETYPE_SHA256"
step freetype
meson_static -Dharfbuzz=disabled -Dpng=disabled -Dbrotli=disabled -Dbzip2=disabled -Dzlib=internal
done_step

fetch_tar fribidi "$FRIBIDI_URL" "$FRIBIDI_SHA256"
step fribidi
meson_static -Ddocs=false -Dtests=false -Dbin=false
done_step

fetch_tar harfbuzz "$HARFBUZZ_URL" "$HARFBUZZ_SHA256"
step harfbuzz
meson_static --auto-features=disabled -Dfreetype=enabled -Dtests=disabled -Dutilities=disabled \
    -Dsubset=disabled -Draster=disabled -Dvector=disabled -Dgpu=disabled
done_step

fetch_tar libass "$LIBASS_URL" "$LIBASS_SHA256"
step libass
# CoreText finds the system fonts, so fontconfig is not needed on macOS.
meson_static --auto-features=disabled -Dcoretext=enabled -Dasm=enabled
done_step

git init --quiet "$work/src/ffmpeg"
git -C "$work/src/ffmpeg" fetch --quiet --depth 1 https://github.com/FFmpeg/FFmpeg.git "$FFMPEG_COMMIT"
git -C "$work/src/ffmpeg" checkout --quiet FETCH_HEAD
step ffmpeg
./configure \
    --prefix="$prefix" \
    --pkg-config-flags=--static \
    --extra-version=PortableShift \
    --extra-cflags="-I$prefix/include" \
    --extra-ldflags="-L$prefix/lib" \
    --extra-libs="-lc++" \
    --enable-gpl --enable-version3 --enable-nonfree \
    --disable-autodetect --enable-pthreads --enable-zlib --enable-bzlib --enable-iconv \
    --enable-audiotoolbox \
    --enable-libx264 --enable-libmp3lame --enable-libfdk-aac \
    --enable-libass --enable-libfreetype --enable-libfribidi --enable-libharfbuzz \
    --enable-libzimg --enable-libsoxr --enable-libdav1d \
    --disable-debug --disable-doc --disable-ffplay \
    || { tail -n 80 ffbuild/config.log; exit 1; }
make -j"$jobs"
done_step

mkdir -p "$out/bin" "$out/licenses"
cp ffmpeg ffprobe "$out/bin/"
cp COPYING.GPLv3 LICENSE.md "$out/licenses/"
for program in "$out/bin/ffmpeg" "$out/bin/ffprobe"; do
    strip -x "$program"
    codesign --force --sign - "$program"
    # Anything outside macOS itself would be missing on the user's computer.
    if otool -L "$program" | tail -n +2 | grep -vE '^[[:space:]]+(/usr/lib/|/System/Library/)'; then
        echo "$program links to libraries that are not part of macOS" >&2
        exit 1
    fi
done

cat > "$out/SOURCE.txt" <<EOF
FFmpeg $FFMPEG_TAG ($FFMPEG_COMMIT), https://github.com/FFmpeg/FFmpeg
Built by packaging/ffmpeg/build-macos.sh for macOS $MACOSX_DEPLOYMENT_TARGET and later (arm64),
with x264, LAME 3.100, fdk-aac 2.0.3, zimg 3.0.6, soxr 0.1.3, dav1d 1.6.0,
FreeType 2.15.0, FriBidi 1.0.18, HarfBuzz 15.2.0 and libass 0.17.5.
This is a non-free build (--enable-nonfree): FFmpeg's licence does not permit
redistributing it.
EOF

ls -l "$out/bin"
