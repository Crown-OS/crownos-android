#!/usr/bin/env bash
# Exercise the running kernel without using the system's Android devices.
set -euo pipefail
here=$(cd -- "$(dirname -- "$0")" && pwd)
work=$(mktemp -d)
trap '[[ ! -f "$work/test" ]] || rm -- "$work/test"; rmdir "$work"' EXIT
cc -Wall -Wextra -Werror -O2 "$here/binder-roundtrip.c" -o "$work/test"
uname -r
timeout 20 unshare --user --map-root-user --mount --pid --fork --kill-child sh -ec '
    mount -t binder binder /mnt
    cd /mnt
    exec "$1"
' sh "$work/test"
