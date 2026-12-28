#!/bin/sh
cd "$(dirname "$0")" || exit 1
PATH="$PWD/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"
export PATH
exec python3 pocketshift.py
