# Developing YAiST

Running from source, the command line, how changes get their privileges,
configuration, demos and screenshots. For what YAiST is, see the
[README](../README.md); for the design, [PLAN.md](../PLAN.md).

## Running from source

```sh
# 1. The local model (packaged llama-server, else rootless podman; first
#    start downloads ~2.5 GB). Without a usable discrete GPU it runs in CPU
#    mode, see docs/handbook/modules/assistant.adoc
scripts/llm-server.sh

# 2. Build (needs cargo; without it, builds in a Leap 16.0 container)
cargo build                      # or: scripts/build-in-container.sh build

# 3. Use it
target/debug/yaist-gui           # desktop
target/debug/yaist               # terminal (ctrl-q quits)
target/debug/yaist-gui --compact # only the conversation, in a small window
scripts/applet.sh                # the panel icon (yaist-applet), once the desktop has a tray
```

`yaist-applet` puts the YAiST logo in the panel's tray over the
StatusNotifierItem protocol: KDE Plasma, Xfce's Status Tray plugin, GNOME
with the AppIndicator extension (`gnome-shell-extension-appindicator`,
version 60 or later for GNOME 48; neither Leap 16.1 nor Tumbleweed ships
it, home:lkocman:YAiST does). A click starts `yaist-gui --compact` next to
it, a second click sends that window SIGUSR1, which closes it unless a
change runs or waits for an answer. `yaist-applet --autostart` (the login
entry) waits for a tray that comes up after it. `scripts/applet.sh`
checks for a tray first and on GNOME turns the extension on when it's
installed.

To get YAiST into the desktop's app menu with its icon (development build,
no root): `scripts/dev-install-desktop.sh`.

## Command line

```sh
yaist run /firewall overview             # any read action
yaist run /firewall open-port 8080 --yes # changes need --yes
yaist run /upgrade release-notes 16.1    # what's new in Leap 16.1 for this system
yaist ask "is ssh running?"              # one request through the agent; plans are never applied
yaist help [module]                      # all /commands
yaist tools                              # the tool definitions the model sees
```

## Clean test containers

To try changes as root, and migrations above all, without touching your
machine, start a clean, throwaway container with the YAiST you built
mounted at `/yaist` (on `PATH`):

```sh
scripts/build-in-container.sh build      # the binaries go into target/debug
scripts/clean-leap160-container.sh       # Leap 16.0
scripts/clean-leap161-container.sh       # Leap 16.1
scripts/clean-tumbleweed-container.sh    # Tumbleweed

# inside, as root (no pkexec needed):
yaist run /upgrade targets
yaist run /upgrade migrate leap:16.1 --yes
```

Each run pulls the image again and replaces an older container of the same
name (`yaist-clean-<release>`). Options: `--update` brings the system up to
date first (where a migration starts from), `--keep` keeps the container
after you exit (`podman start -ai yaist-clean-leap160` gets you back in),
`--release` mounts `target/release`, `--no-pull` uses the image you
already have, and `-- CMD…` runs a command instead of a shell. `--gui`
starts `yaist-gui` straight away instead, as root and drawn on your Wayland
session (it installs the Mesa and Wayland libraries it needs first); open a
shell next to it with `podman exec -it yaist-clean-<release> bash -l`. The
containers have no systemd, so services, firewalld and hostname changes fail
there. Packages, repositories and migrations work.

## Privileges

Changes run with your privileges through polkit: systemd, firewalld and
timedated ask for authentication themselves; package, user and SELinux changes
use `pkexec`, and snapshots and Leap upgrades go through `yaist-helper`, a
small privileged program that re-validates its arguments. Plain pkexec asks
for the password every time; `scripts/dev-install-helper.sh` installs the
helper with a polkit policy that keeps the authorisation for a few minutes.
In the planned design all of this moves into a privileged `yaistd` daemon.

## Configuration

| Variable | Default |
|---|---|
| `YAIST_LLM_URL` | `http://127.0.0.1:8080` |
| `YAIST_LLM_MODEL` | `local`: the model name sent to the server |
| `YAIST_WELCOME_ART` | an SVG or PNG shown on the welcome screen instead of the drawn chameleon (e.g. the openSUSE logo) |
| `YAIST_THEME` | `light` or `dark` fixes the GUI's scheme (screenshots); otherwise it follows the desktop's preference through the XDG portal (`org.freedesktop.appearance color-scheme`), light without one |
| `YAIST_TEXT_SIZE` | starts the GUI at this text size (e.g. `150%`) instead of the saved one (`~/.config/yaist/text-size`) |
| `YAIST_FONT_DIR` | `/usr/share/yaist/fonts` |
| `YAIST_HELPER` | path to `yaist-helper`; default: the installed one, else next to the binary |
| `YAIST_RELEASE_NOTES` | a release-notes HTML page to read instead of the installed or online ones (testing) |
| `YAIST_END_OF_LIFE` | pretend the end of support is this date (`YYYY-MM-DD`), to see the END OF LIFE state |
| `YAIST_TOTAL_MEM_KIB` | pretend to have this much memory, to see the below-minimum notice (e.g. `3500000`) |
| `YAIST_OS_RELEASE` | pretend to be another flavour, e.g. `tests/os-release/leap-16.1-immutable` (development; check plans only) |
| `YAIST_MODEL` (llm-server.sh) | `unsloth/Qwen3-4B-Instruct-2507-GGUF:Q4_K_M` |
| `YAIST_MODEL_FILE` (llm-server.sh) | unset; a local GGUF to serve instead of `YAIST_MODEL` (yaist-offline's `yaist-llm.service` uses it) |
| `YAIST_LLM_ALIAS` (llm-server.sh) | `YAIST_MODEL`, or the file name: the model name the server reports |
| `YAIST_LLM_PORT` (llm-server.sh) | `8080` |
| `YAIST_LLM_CTX` (llm-server.sh, and the client) | `32768`: the context in tokens, with an 8-bit KV cache (`-fa on -ctk q8_0 -ctv q8_0`). The tools alone take about 12,000 (`yaist tools` prints them; a test keeps them under `TOOLS_TOKEN_BUDGET`); the client trims the conversation to fit |
| `YAIST_LLM_IMAGE` (llm-server.sh) | `ghcr.io/ggml-org/llama.cpp:server-vulkan` |
| `YAIST_LLM_DEVICE` (llm-server.sh) | `auto`: the discrete GPU if usable (NVIDIA with its driver, AMD with own memory), else CPU mode, marked `@cpu` in the model alias; `gpu` or `cpu` forces one |

## Demos

Type `/demo` and YAiST shows what it does by itself, one stop at a time:
the stops are in `TOUR` in [crates/yaist-ui/src/demo.rs](../crates/yaist-ui/src/demo.rs),
each a title, a few sentences and usually one of the scenes below. While it
plays, a stop's cards come one by one (`ENTRY_GAP`, 1.5 s apart), and the
stop stays for the time to read it (`hold`: about four words a second,
6 to 16 s); using the window holds the next stop back. The demo stops at
the last stop. A bar under the header (a badge in the TUI) has Back,
Pause or Play, Next and Exit demo; `/demo back|pause|play|next|exit` do
the same (without a line in the conversation), and `/clear` ends the demo
too.

In the GUI the conversation takes the widest width the module page
leaves (a panel of its own, so the usual width comes back), and each stop
scrolls from its top: 2 s, then to the bottom over 10 s (`DEMO_SCROLL_*`
in app.rs); scrolling by hand stops it. The bar estimates the time left
from `demo::stop_time` (cards, reading time, browser window). The report
stops (`demo::opens_report`) show the prefilled report with
`demo::preview_in_browser`: the default browser if it is Firefox or of the
Chromium family, as a separate instance with a throwaway profile, killed
after `BROWSER_SECS`; other browsers are skipped. The last stop ends the
demo, unless it loops (kiosk).

While the demo is on, **confirming a change doesn't run it**: the card
says what would have happened. The session checks this in the one place
that runs changes, so panel buttons, Retry and the assistant's plans are
covered too. Reads still run. Two variables change that:

- `YAIST_DEMO_KIOSK=1` starts the demo at launch and loops it, for a
  conference kiosk.
- `YAIST_DEMO_LIVE=1` lets confirmed changes run, and only inside a
  container (podman's `/run/.containerenv` or docker's `/.dockerenv`).

`scripts/demo.sh [--live] [--kiosk] [tumbleweed|leap]` runs the
GUI in a throwaway container on the desktop's Wayland session (needs a
built `target/debug/yaist-gui`). To record a video of the demo, run it with
`--kiosk` and record the window with the desktop's screen recorder (or
`wf-recorder` on wlroots compositors).

States that are hard to reach on purpose, such as a change that failed or
an upgrade half-way, come as made-up scenes; `/demo <scene>` shows one
(Tab lists them). The cards are built from the real actions, with only
their outcome invented. `YAIST_DEMO_SCENE` shows one at start for
screenshots, without the bar; changes don't run there either.

| Scene | Shows |
|---|---|
| `codecs` | full codecs from Packman, waiting for the user's yes |
| `forum-themes` | the ten most asked themes on forums.opensuse.org and the module for each |
| `gaming` | everything for gaming in one plan, waiting for the user's yes |
| `graphics-nvidia` | the Graphics status of an NVIDIA laptop after a kernel update: no kernel module for the running kernel, a Secure Boot key waiting to be enrolled |
| `knowledge` | a problem others had: the knowledge base's real answers for "black screen after nvidia update" and an assistant reply that keeps to their confidence |
| `packagekit-lock` | PackageKit holds the zypper lock: stop it, or Retry |
| `rancher` | "install rancher on this machine", asked from the panel: the Run Rancher card waiting for Confirm |
| `rancher-done` | Rancher running: the address, user name and password, each with its own Copy |
| `report-disk-full` | a Leap upgrade that ran out of disk space: "Probably not a bug", free space and continue |
| `report-distro` | a package's `%post` script fails: "Report a Tumbleweed bug" suggested |
| `report-yaist` | YAiST misreads zypper: "Report a YAiST issue" suggested |
| `selinux-not-set-up` | the SELinux panel on a system that boots with AppArmor |
| `selinux-permissive` | SELinux permissive until the next reboot |
| `snapshot-space` | where the disk space went: what each snapshot holds |
| `snapshots-off` | the Snapshots panel with snapper missing on btrfs: the switch off, "Set up snapshots" |
| `snapshots-unavailable` | the Snapshots panel on ext4: snapshots unavailable, keep a backup |
| `update-done` | a finished system update: what it changed |
| `update-preview` | a system update before it runs: what it brings |
| `upgrade-done` | a finished upgrade: roll back, or "What's new in Leap 16.1" |
| `upgrade-incomplete` | an upgrade that stopped part-way: continue it or roll back |
| `upgrade-no-snapshot` | an upgrade proposed with snapshots off: "Set up snapshots first" instead of Confirm |
| `upgrade-running` | an upgrade under way, offering what's new meanwhile ("Tell me" really reads the notes) |
| `whats-new` | what that tells: the release-notes entries for this system and a summary |

The scenes are in [crates/yaist-ui/src/demo.rs](../crates/yaist-ui/src/demo.rs).

## Screenshots

`scripts/screenshots.sh` regenerates `docs/screenshots`: the GUI runs in a
throwaway Tumbleweed container and draws on the desktop's Wayland session.
Arguments pick the shots (`scripts/screenshots.sh whats-new`); none takes
them all. It needs a built `target/debug/yaist-gui`, Wayland and ImageMagick.

The GUI takes one shot and quits when told:

| Variable | Does |
|---|---|
| `YAIST_SCREENSHOT` | saves a frame to this `.ppm` file, then quits |
| `YAIST_SCREENSHOT_DELAY` | seconds before the shot (default 4) |
| `YAIST_MODULE` | selects module N at start |
| `YAIST_WINDOW_SIZE` | the window's size at start, `WIDTHxHEIGHT` (e.g. `1360x2400` for a shot of a whole page); default 1360x860 |
| `YAIST_DEMO` | submits this request at start, as if typed |
| `YAIST_DEMO_CONFIRM` | `1` confirms the plan the request raises |
| `YAIST_DEMO_CLICK` | `x,y[,clicks[,seconds]]` clicks there (2 for a double-click), after 2 seconds or as given |
| `YAIST_DEMO_SCENE` | shows a demo scene at start, without the `/demo` line or the demo bar |
| `YAIST_DEMO_KIOSK` | `1` starts `/demo` at launch and loops it, for a kiosk |
| `YAIST_DEMO_LIVE` | `1` lets changes confirmed in the demo run; only inside a container (`scripts/demo.sh --live`) |
| `YAIST_DEMO_TYPE` | types this into the conversation input at start, without sending it; each tab presses Tab (e.g. `$'/demo \t\t'` shows the completion) |

## The knowledge base

`docs/knowledge-base/*.md` (what users ask on forums.opensuse.org and what
fixed it) is compiled into YAiST: `crates/yaist-modules/build.rs` turns
every page into an `include_str!`, `crates/yaist-modules/src/knowledge.rs`
parses and searches them. It works offline and needs nothing installed,
but **a changed page needs a rebuild**. `cargo test` fails on a page whose
answer lacks its `In YAiST:`, `Threads:` or `Confidence:` line, or has an
unknown confidence level. The layout and the confidence rules are in
[docs/knowledge-base/README.md](knowledge-base/README.md).

## Packages on src.opensuse.org

`scripts/obs-package-update.sh` refreshes a package on src.opensuse.org to
a snapshot of its upstream (the url in its `_service`) and opens a pull
request there as yaist-bot, or updates the open one; a maintainer merges,
and OBS builds through scmsync. `DRY_RUN=1` shows the commit without
pushing.

| Workflow | Package | When |
|---|---|---|
| `obs-package.yml` | `lkocman/YAiST` (yaist) | every merge to main |
| `release-notes-package.yml` | `lkocman/release-notes-openSUSE`, which YAiST reads for what's new in an upgrade | every Monday |

Both use the secret `OBS_BOT_TOKEN` in the `src.opensuse.org` environment.
The script makes yaist-bot's fork when it has none, and writes a
`.changes` entry when the package's services don't (release-notes).

## The openSUSE Handbook

`docs/handbook` is a book (AsciiDoc, CC-BY-SA-4.0) with one chapter per
module, `modules/<module>.adoc`, included from `opensuse-handbook.adoc`.
Chapters are written by hand, except blocks between
`// BEGIN GENERATED <key>` and `// END GENERATED`: one per action (what it
does, whether it asks first, its options, the terminal commands on each
flavour) and one per module (the at-a-glance table). They are rendered from
the `ActionSpec`s and `reg.shell` equivalents, so after changing an action:

```sh
scripts/build-in-container.sh run -p yaist --bin yaist -- docs
```

This rewrites the blocks, adds a stub section (marked `TODO(handbook)`) for
a new action and a stub chapter for a new module, which you then add to the
book. `cargo test` fails while the handbook is out of date.
`scripts/build-handbook.sh [pdf] [epub] [html]` builds the book into
`target/handbook` (in a container; `scripts/handbook-build.sh` is the build
itself, shared with CI). The Handbook workflow builds it for every push and
pull request, publishes it on GitHub Pages from main and attaches the PDF
and EPUB to published releases.

## Layout

```
crates/yaist-core      action model: specs, validation, /command syntax, registry
crates/yaist-modules   system, users, firewall, selinux, packages, repos, …
crates/yaist-agent     llama-server client and tool-calling agent
crates/yaist-ui        shared client model (state, plans, forms, palette, demos)
apps/yaist             TUI + CLI
apps/yaist-gui         egui desktop app
docs/handbook          the openSUSE Handbook, one chapter per module
```
