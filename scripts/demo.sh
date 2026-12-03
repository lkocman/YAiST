#!/bin/bash
# The demo (/demo) in a throwaway container, for a talk or a conference
# kiosk. The GUI runs as root in an openSUSE container and draws on this
# desktop's Wayland session, like scripts/screenshots.sh. With --live,
# changes confirmed in the demo really run, inside the container only
# (YAIST_DEMO_LIVE works nowhere else); without it they don't run at all.
# --kiosk plays the demo by itself and loops (default 20 s a stop).
# Needs a built target/debug/yaist-gui (scripts/build-in-container.sh build).
#
#   scripts/demo.sh [--live] [--kiosk[=SECONDS]] [tumbleweed|leap]
set -euo pipefail
cd "$(dirname "$0")/.."
LIVE= KIOSK= IMAGE=registry.opensuse.org/opensuse/tumbleweed:latest
for a in "$@"; do
    case $a in
        --live) LIVE=1 ;;
        --kiosk) KIOSK=20 ;;
        --kiosk=*) KIOSK=${a#--kiosk=} ;;
        tumbleweed) IMAGE=registry.opensuse.org/opensuse/tumbleweed:latest ;;
        leap) IMAGE=registry.opensuse.org/opensuse/leap:16.0 ;;
        *) sed -n '2,10s/^# \{0,1\}//p' "$0"; exit 2 ;;
    esac
done
[ -x target/debug/yaist-gui ] || { echo "build first: scripts/build-in-container.sh build" >&2; exit 1; }
NAME=yaist-demo
podman rm -f "$NAME" >/dev/null 2>&1 || true
trap 'podman rm -f "$NAME" >/dev/null 2>&1' EXIT
podman run -d --name "$NAME" --network host --security-opt label=disable --device /dev/dri \
    -v "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY":/tmp/wl/wayland-0 -v "$PWD":/src:ro \
    -e XDG_RUNTIME_DIR=/tmp/wl -e WAYLAND_DISPLAY=wayland-0 -e YAIST_FONT_DIR=/src/assets/fonts \
    "$IMAGE" sleep infinity >/dev/null
echo "Preparing the container…"
podman exec "$NAME" bash -c 'zypper -q -n --gpg-auto-import-keys refresh && zypper -q -n in --no-recommends \
    Mesa-dri Mesa-libEGL1 Mesa-libGL1 libwayland-client0 libwayland-egl1 libwayland-cursor0 libxkbcommon0' >/dev/null
ENV=()
[ -n "$LIVE" ] && ENV+=(-e YAIST_DEMO_LIVE=1)
[ -n "$KIOSK" ] && ENV+=(-e "YAIST_DEMO_KIOSK=$KIOSK")
[ -z "$KIOSK" ] && echo "Type /demo in YAiST to start the demo."
podman exec "${ENV[@]}" "$NAME" /src/target/debug/yaist-gui
