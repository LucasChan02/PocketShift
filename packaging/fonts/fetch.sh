#!/usr/bin/env bash
# Downloads the bundled CJK fonts into vendor/fonts and checks them. All are
# under the SIL OFL 1.1.
#
#   packaging/fonts/fetch.sh
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
dir="$root/vendor/fonts"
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

# Noto Sans CJK Medium: one file with the TC, SC, JP and KR faces. The default
# subtitle font.
noto="https://raw.githubusercontent.com/notofonts/noto-cjk/Sans2.004"
get NotoSansCJK-Medium.ttc "$noto/Sans/OTC/NotoSansCJK-Medium.ttc" \
    197d5e1e019faca33a4d55931c7d68b8056f3b97cb862049f5cb8de9efdfb8ce
get NotoSansCJK-OFL.txt "$noto/LICENSE" \
    6a73f9541c2de74158c0e7cf6b0a58ef774f5a780bf191f2d7ec9cc53efe2bf2

# IBM Plex Sans TC 1.1.1, SC 1.1.0 and JP 3.0.0: the Chinese and Japanese
# interface, and optional subtitle fonts.
plex() {
    local region="$1" commit="$2" weight="$3" expected="$4"
    local file="IBMPlexSans$(echo "$region" | tr a-z A-Z)-$weight.otf"
    get "$file" "https://raw.githubusercontent.com/IBM/plex/$commit/packages/plex-sans-$region/fonts/complete/otf/hinted/$file" "$expected"
}
tc_sc=222657a016f31e6d913ede88520de7dec84dc81b
jp=89cba80dad75561262e758f4b6ddd474c5119796
plex tc "$tc_sc" Regular 803fca2ba2a788c2ab164aa07dc5a073cb6e55b7381744ae318d8520f1bbd562
plex tc "$tc_sc" SemiBold 6b54122de69a8cd9fec42939de38fed62dd6c5b5db3bbf2e9845324f44450727
plex sc "$tc_sc" Regular fc42109cec4e0af7efd4d4d7f6de138d00e87b8b48987432808e43af33580530
plex sc "$tc_sc" SemiBold de742347a08883a5dc8328da496e45e7b661900204e307cfa4c07920a403b260
plex jp "$jp" Regular 104b96ea945c497a82ff50bc40e52fd2f2c7aa492df08d605a9ab8638375be5e
plex jp "$jp" SemiBold 48c271572019cd6de270d0ef11fdf3ef7d8460e3a631236bf3544734f8d8370d
echo "fonts ready in $dir"
