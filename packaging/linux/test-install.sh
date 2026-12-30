#!/usr/bin/env bash
# In a clean container: installs a .deb or .rpm, converts with the installed
# command-line program and starts the app.
#
#   packaging/linux/test-install.sh <package>
set -euo pipefail

package="${1:?usage: test-install.sh <package>}"
packaging="$(cd "$(dirname "$0")/.." && pwd)"

# Only what the package itself requires, then a virtual display for the app.
if command -v apt-get > /dev/null; then
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -qq
    apt-get install -y -qq --no-install-recommends "$package" > /dev/null
    apt-get install -y -qq --no-install-recommends xvfb xauth > /dev/null
else
    dnf install -y -q --setopt=install_weak_deps=False "$package"
    dnf install -y -q --setopt=install_weak_deps=False \
        findutils xorg-x11-server-Xvfb xorg-x11-xauth
fi

bash "$packaging/smoke-test.sh" /usr/bin/portableshift-cli /usr/lib/portableshift/bin/ffmpeg

# Still running when the time is up means it started.
code=0
xvfb-run -a timeout 20 PortableShift || code=$?
[[ $code == 124 ]] || { echo "the app exited with $code" >&2; exit 1; }
echo "app started"
