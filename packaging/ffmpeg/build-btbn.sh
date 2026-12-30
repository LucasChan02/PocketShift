#!/usr/bin/env bash
# Builds a static, non-free FFmpeg for Windows or Linux x86-64 with a pinned
# checkout of BtbN/FFmpeg-Builds. Needs Docker (with buildx) and git.
#
#   packaging/ffmpeg/build-btbn.sh <win64|linux64> <output-dir>
#
# Output: <output-dir>/bin/{ffmpeg,ffprobe}[.exe], licenses/, SOURCE.txt
set -euo pipefail

target="${1:?usage: build-btbn.sh <win64|linux64> <output-dir>}"
out="${2:?usage: build-btbn.sh <win64|linux64> <output-dir>}"
here="$(cd "$(dirname "$0")" && pwd)"
# shellcheck source=recipe.env
source "$here/recipe.env"

case "$target" in
    win64 | linux64) ;;
    *) echo "unknown target: $target" >&2; exit 2 ;;
esac

mkdir -p "$out"
out="$(cd "$out" && pwd)"
work="${FFMPEG_WORK_DIR:-$PWD/target/ffmpeg-build}"
src="$work/FFmpeg-Builds"

# BtbN clones FFmpeg by tag, so make sure the tag still means the pinned commit.
tagged="$(git ls-remote https://github.com/FFmpeg/FFmpeg.git "refs/tags/$FFMPEG_TAG^{}" | cut -f1)"
[[ "$tagged" == "$FFMPEG_COMMIT" ]] ||
    { echo "$FFMPEG_TAG is at '$tagged', recipe.env expects $FFMPEG_COMMIT" >&2; exit 1; }

# A fresh checkout, keeping the library sources an earlier run downloaded. They
# must stay real files inside the checkout: it is Docker's build context.
mkdir -p "$work"
if [[ -d "$src/.cache/downloads" ]]; then
    rm -rf "$work/downloads"
    mv "$src/.cache/downloads" "$work/downloads"
fi
rm -rf "$src"
mkdir -p "$src/.cache"
if [[ -d "$work/downloads" ]]; then
    mv "$work/downloads" "$src/.cache/downloads"
fi
git -C "$src" init --quiet
git -C "$src" remote add origin https://github.com/BtbN/FFmpeg-Builds.git
git -C "$src" fetch --quiet --depth 1 origin "$BTBN_SHA"
git -C "$src" checkout --quiet FETCH_HEAD

# Trim BtbN's ~100 libraries down to what PortableShift uses. FFmpeg's own codecs,
# demuxers and filters are all still built. To add a library, list its
# scripts.d entry here and its name in `libs` below.
keep=(
    10-mingw-std-threads.sh 10-mingw.sh 10-xorg-macros.sh 15-base.sh
    20-libiconv.sh 20-zlib.sh
    25-fribidi.sh 25-libxml2.sh 25-xz.sh
    45-fonts 45-libunibreak.sh
    50-dav1d.sh 50-fdk-aac.sh 50-libass.sh 50-libmp3lame.sh 50-soxr.sh
    50-x264.sh 50-zimg.sh
    zz-final.sh
)
libs=(
    libiconv zlib fribidi libxml2 xz fonts
    dav1d fdk-aac libass libmp3lame soxr x264 zimg
)

for entry in "${keep[@]}"; do
    [[ -e "$src/scripts.d/$entry" ]] || { echo "BtbN has no scripts.d/$entry" >&2; exit 1; }
done
for path in "$src"/scripts.d/*; do
    [[ " ${keep[*]} " == *" ${path##*/} "* ]] || rm -rf "$path"
done
{
    printf '\nffbuild_depends() {\n'
    printf '    echo %s\n' "${libs[@]}"
    printf '}\n'
} >> "$src/scripts.d/zz-final.sh"

cp "$here/btbn-addin.sh" "$src/addins/portableshift.sh"

# BtbN derives its image names from GITHUB_REPOSITORY. Point them at BtbN so
# that QUICKBUILD can start from their published toolchain images; nothing is
# pushed anywhere.
export GITHUB_REPOSITORY=BtbN/FFmpeg-Builds
export QUICKBUILD=1
export GIT_BRANCH_OVERRIDE="$FFMPEG_TAG"
export FFBUILD_OUTPUT_DIR="$out"

branch="${FFMPEG_TAG#n}"
addin="$(cut -d. -f1,2 <<< "$branch")"
[[ -f "$src/addins/$addin.sh" ]] || { echo "BtbN has no addin for FFmpeg $addin" >&2; exit 1; }

(
    cd "$src"
    # Some library sources come from slow or flaky hosts. A second attempt
    # keeps what was already downloaded and built.
    ./makeimage.sh "$target" nonfree "$addin" portableshift ||
        ./makeimage.sh "$target" nonfree "$addin" portableshift
    ./build.sh "$target" nonfree "$addin" portableshift
)

# BtbN ships no licence file with non-free builds.
mkdir -p "$out/licenses"
for file in COPYING.GPLv3 LICENSE.md; do
    curl --fail --silent --show-error --location --retry 5 \
        "https://raw.githubusercontent.com/FFmpeg/FFmpeg/$FFMPEG_COMMIT/$file" \
        --output "$out/licenses/$file"
done

toolchain="$(docker image inspect --format '{{index .RepoDigests 0}}' \
    ghcr.io/btbn/ffmpeg-builds/base:latest 2>/dev/null || echo unknown)"
cat > "$out/SOURCE.txt" <<EOF
FFmpeg $FFMPEG_TAG ($FFMPEG_COMMIT), https://github.com/FFmpeg/FFmpeg
Built with https://github.com/BtbN/FFmpeg-Builds at $BTBN_SHA
Target: $target, variant: nonfree, libraries: ${libs[*]}
Toolchain base image: $toolchain
This is a non-free build (--enable-nonfree): FFmpeg's licence does not permit
redistributing it.
EOF

ls -l "$out/bin"
