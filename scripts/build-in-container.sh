#!/bin/bash
# Builds YAiST inside a rootless openSUSE container, for machines without a
# Rust toolchain. Arguments go to cargo (default: build). The binaries land
# in target/ as usual and run on the distribution the image is based on
# (Leap 16.0 by default; edit scripts/build.Containerfile for another).
set -euo pipefail
cd "$(dirname "$0")/.."
IMAGE=localhost/yaist-build:leap16
CARGO_CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/yaist/cargo-home"
mkdir -p "$CARGO_CACHE"
if ! podman image exists "$IMAGE"; then
    podman build -t "$IMAGE" -f scripts/build.Containerfile scripts
fi
[ $# -gt 0 ] || set -- build
# No relabelling (:Z): each run gave the tree its own private SELinux
# label, so builds side by side (git worktrees inside this tree) locked
# each other out with "Permission denied" in target/. label=disable runs
# this one container unconfined instead.
exec podman run --rm \
    --userns=keep-id --security-opt label=disable \
    -v "$PWD":/src -v "$CARGO_CACHE":/cargo \
    -e CARGO_HOME=/cargo -w /src \
    "$IMAGE" cargo "$@"
