#!/usr/bin/env bash
# Downloads the bundled subtitle font into vendor/fonts and checks it.
# Noto Sans CJK Medium (SIL OFL 1.1): one file with the TC, SC, JP and KR faces.
#
#   packaging/fonts/fetch.sh
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
dir="$root/vendor/fonts"
repo="https://raw.githubusercontent.com/notofonts/noto-cjk/Sans2.004"
mkdir -p "$dir"

sha256() {
    if command -v sha256sum > /dev/null; then
        sha256sum "$1"
    else
        shasum -a 256 "$1"
    fi | cut -d ' ' -f 1
}

get() {
    local name="$1" url="$2" expected="$3"
    local file="$dir/$name"
    if [[ -f "$file" && "$(sha256 "$file")" == "$expected" ]]; then
        return
    fi
    curl -fsSL --retry 3 --retry-delay 5 -o "$file.part" "$url"
    if [[ "$(sha256 "$file.part")" != "$expected" ]]; then
        rm -f "$file.part"
        echo "checksum mismatch for $url" >&2
        exit 1
    fi
    mv "$file.part" "$file"
}

get NotoSansCJK-Medium.ttc "$repo/Sans/OTC/NotoSansCJK-Medium.ttc" \
    197d5e1e019faca33a4d55931c7d68b8056f3b97cb862049f5cb8de9efdfb8ce
get NotoSansCJK-OFL.txt "$repo/LICENSE" \
    6a73f9541c2de74158c0e7cf6b0a58ef774f5a780bf191f2d7ec9cc53efe2bf2
echo "font ready in $dir"
