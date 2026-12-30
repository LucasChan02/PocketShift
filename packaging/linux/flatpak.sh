#!/usr/bin/env bash
# Builds a single-file Flatpak from an unpacked Linux tarball.
#
#   packaging/linux/flatpak.sh <PortableShift-folder> [output-dir]
#
# Needs flatpak; the runtime is installed for the current user.
set -euo pipefail

app="$(cd "${1:?usage: flatpak.sh <PortableShift-folder> [output-dir]}" && pwd)"
out="${2:-dist}"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
cd "$(dirname "$0")/../.."
# shellcheck source=layout.sh
source packaging/linux/layout.sh

id=io.github.lucaschan02.PortableShift
runtime=26.08

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak install --user --noninteractive flathub \
    "org.freedesktop.Platform//$runtime" "org.freedesktop.Sdk//$runtime"

flatpak build-init "$work/build" "$id" org.freedesktop.Sdk org.freedesktop.Platform "$runtime"
layout "$app" "$work/build/files" "$id"
# Host files: media, subtitle files beside them and a PSP's storage must be
# readable by path. Temporary files stay in the sandbox's /tmp, which is memory.
flatpak build-finish "$work/build" \
    --command=PortableShift \
    --share=ipc --socket=wayland --socket=fallback-x11 \
    --filesystem=host --filesystem=/media --filesystem=/run/media --filesystem=/mnt
flatpak build-export "$work/repo" "$work/build"
flatpak build-bundle --runtime-repo=https://flathub.org/repo/flathub.flatpakrepo \
    "$work/repo" "$out/PortableShift-linux-x64.flatpak" "$id"

ls -l "$out/PortableShift-linux-x64.flatpak"
