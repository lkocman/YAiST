# Locale, keyboard, input, fonts

Language packs, fonts, virtual keyboards and input came up in 125 topics over the past two years.

## The installer was set to Polish (or another language) but the system and KDE apps stay in English on Leap 16

Agama did not install all the language packages. Tell zypper to pull in everything for the language:

```sh
sudo zypper addlocale pl
```

(use your language code). A moderator also noted that missing or partial translations of single apps are an upstream matter. Leap 16.0 with Plasma 6.

In YAiST: not yet: a language-pack action ("zypper addlocale") is missing.

Threads: [Can't change language in KDE apps](https://forums.opensuse.org/t/189296)

Confidence: high (accepted, 2 likes, Leap 16.0, 2025); reviewed: no

## Fonts lost their style after a Tumbleweed update (June 2026)

fontconfig 2.18 in the snapshot of 6 June 2026 broke family matching. fontconfig 2.18.1 is in snapshot 20260609, which fixes most of it. The packager says one step is still needed in some setups: in your own `fonts.conf`, change the `binding` of the edit from `weak` to `strong`. Update first, then check.

```sh
sudo zypper dup
```

In YAiST: helps: "Packages → Update system". The `fonts.conf` edit is not yet.

Threads: [Broken fonts after June 6, 2026 zypper dup](https://forums.opensuse.org/t/194291)

Confidence: high (accepted, 3 likes, answer from the fontconfig maintainer, Tumbleweed 2026); reviewed: no

## The KDE Plasma on-screen keyboard is missing (Plasma 6.6, tablet mode)

The new Plasma Keyboard needs more than the package. After `zypper in plasma6-keyboard`, the SDDM configuration (a file in `/etc/sddm.conf.d/`) gets this line under `[Wayland]`:

```sh
CompositorCommand=kwin_wayland --no-lockscreen --no-global-shortcuts --inputmethod plasma-keyboard --locale1
```

and `kwinrc` (in `/etc/xdg/` or `~/.config/`) gets under `[Wayland]`: `InputMethod[$e]=/usr/share/applications/org.kde.plasma.keyboard.desktop` and `VirtualKeyboardEnabled=true`. The Flatpak version of the keyboard does not work this way. The packager admitted the packaging missed these steps, so a later update may do it for you. Tumbleweed, February 2026.

In YAiST: not yet: it would need an action to configure the on-screen keyboard.

Threads: [KDE Plasma virtual keyboard missing](https://forums.opensuse.org/t/191959)

Confidence: medium (accepted, 2 likes, asker confirmed; lowered because it edits login-manager configuration and may be fixed by packaging); reviewed: no

## Microsoft TrueType fonts (Arial and others) after upgrading to Leap 16.0

`fetchmsttfonts` is no longer in the Leap 16 repositories. The answer links to a Leap 16 RPM (`fetchmsttfonts-12.0-lp160…`). Download it and install it locally; don't use the one-click installer. It is only a script, so running it directly also works. Leap 16.0.

In YAiST: not yet: no action for the font installer. "Packages → Install" would install a package from a repository only.

Threads: [Getting ttf fonts in Leap 16.0](https://forums.opensuse.org/t/189153)

Confidence: medium (accepted, asker confirmed, regular member, Leap 16.0); reviewed: no

## How do I install a Windows font such as Segoe UI Variable?

Download the font from its website, unpack the zip, select all `.ttf` files and open them with KFonts to install them for your user. Check the font's licence first.

In YAiST: not yet.

Threads: [How to install Windows 11 fonts (Segoe UI Variable)](https://forums.opensuse.org/t/181193)

Confidence: low (accepted, but from a newer member and not confirmed by the asker); reviewed: no
