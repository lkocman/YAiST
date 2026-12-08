#!/bin/bash
# Starts yaist-applet from this checkout (target/debug, or target/release
# with --release), after checking that the desktop has a tray to show it
# in. Build it first: scripts/build-in-container.sh build
set -euo pipefail
cd "$(dirname "$0")/.."

profile=debug
if [ "${1:-}" = "--release" ]; then
    profile=release
    shift
fi
bin="target/$profile/yaist-applet"
if [ ! -x "$bin" ] || [ ! -x "target/$profile/yaist-gui" ]; then
    flag=""
    [ "$profile" = release ] && flag=" --release"
    echo "No $bin or yaist-gui yet; build first: scripts/build-in-container.sh build$flag" >&2
    exit 1
fi

# Something on the session bus has to show tray icons (the
# StatusNotifierWatcher): Plasma itself, Xfce's Status Tray plugin, or
# GNOME's AppIndicator extension.
has_tray() {
    if command -v busctl >/dev/null; then
        busctl --user list --no-legend 2>/dev/null | grep -q '^org\.kde\.StatusNotifierWatcher '
    else
        gdbus call --session --dest org.freedesktop.DBus --object-path /org/freedesktop/DBus \
            --method org.freedesktop.DBus.NameHasOwner org.kde.StatusNotifierWatcher 2>/dev/null | grep -q true
    fi
}

if ! has_tray; then
    case "${XDG_CURRENT_DESKTOP:-}" in
    *GNOME*)
        uuid=appindicatorsupport@rgcjonas.gmail.com
        if [ "$(gsettings get org.gnome.shell disable-user-extensions 2>/dev/null)" = true ]; then
            cat >&2 <<EOF
GNOME has all extensions turned off (the main switch in the Extensions app),
so the AppIndicator extension can't add the tray. Turn them on:
  gsettings set org.gnome.shell disable-user-extensions false
then run this again.
EOF
            exit 1
        fi
        if [ -d "/usr/share/gnome-shell/extensions/$uuid" ] || [ -d "$HOME/.local/share/gnome-shell/extensions/$uuid" ]; then
            if ! gnome-extensions info "$uuid" >/dev/null 2>&1; then
                echo "The AppIndicator extension is installed, but GNOME loads new extensions only at login: log out and in, then run this again." >&2
                exit 1
            fi
            echo "Turning on the AppIndicator extension ($uuid)."
            gnome-extensions enable "$uuid"
            sleep 1
        else
            cat >&2 <<EOF
GNOME shows no tray icons without the AppIndicator extension, and it isn't
installed. Install gnome-shell-extension-appindicator (home:lkocman:YAiST),
or from https://extensions.gnome.org/extension/615/appindicator-support/
then log out and in again (Wayland loads new extensions only at login).
EOF
            exit 1
        fi
        ;;
    *XFCE*)
        echo "Xfce shows tray icons with the Status Tray plugin: Panel → Add New Items → Status Tray." >&2
        exit 1
        ;;
    *)
        echo "Nothing on this desktop shows tray icons (no org.kde.StatusNotifierWatcher on the session bus)." >&2
        exit 1
        ;;
    esac
    has_tray || { echo "Still no tray; try logging out and in again." >&2; exit 1; }
fi

exec "$bin" "$@"
