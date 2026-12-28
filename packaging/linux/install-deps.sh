#!/usr/bin/env bash
# Packages needed to compile the GUI (Iced/winit) on Ubuntu or Debian.
set -euo pipefail

sudo apt-get update
sudo apt-get install -y --no-install-recommends \
    build-essential pkg-config \
    libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev \
    libvulkan-dev
