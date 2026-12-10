# YAiST: 5-minute lightning talk

Why, the key ideas, three demos that speak for themselves, the handbook.
About 500 spoken words, which leaves room for the demos. **Bold** is
what you do on screen. Times are where you should be by then.

## Before the talk

- **Upgrade:** `scripts/clean-leap160-container.sh --gui`, a throwaway
  Leap 16.0 with YAiST, the 16.1 banner showing. A container has no btrfs,
  so YAiST asks once more: *Upgrade without a snapshot*. Expect that.
- **Rancher:** Rancher Desktop installed and running on the laptop.
  Pull `rancher/rancher` beforehand (`docker pull rancher/rancher`), or
  the conference Wi-Fi decides your timing.
- **Codecs:** nothing. You only show the card and Cancel.
- The YAiST logo in the GNOME top bar, the handbook in a browser tab.
- Record a test run first and time it.

---

## 0:00 Why (40 s)

> Every time we post a news item, like the invitation to the Leap 16.1
> release party, the first comments ask: when is YaST coming back? Every
> time I stand at the openSUSE booth, most recently at Open Source Summit
> Europe, someone asks the same thing. That question started this.
>
> YaST isn't coming back. So: what would YaST look like if we built it
> today? Instead of guessing, we read all 6,386 questions on the forums
> from the past two years and started with the hottest: NVIDIA drivers,
> failed updates, release upgrades, repositories. YAiST already fixes or
> helps with 30 % of them; a knowledge base from solved threads explains
> another 32 %.

## 0:40 The key ideas (50 s)

> I grew up on SMIT on AIX: press F6 and it shows you the command it will
> run. At about twenty I rewrote it as SMAT, for Solaris, Linux and the
> rest, to "educate users by reviewing generated commands before
> execution". YAiST is that tool in 2026:
>
> - Ask in plain words, type a `/command`, or click a panel: the same
>   actions behind all three.
> - Every change is a card with the commands it runs, and it waits for
>   you.
> - The AI can only do what you could pick yourself. No shell, no web: it
>   proposes, you decide.
> - Everything runs locally, nothing leaves the machine. No GPU needed:
>   CPU mode even sets up the NVIDIA driver, and then the model runs on
>   the GPU.
> - Desktop or terminal: a GUI in egui, its look inspired by ArtCraft,
>   and a TUI in ratatui (yes, really), with the same layout and the
>   same actions, so it works over SSH too, like YaST's ncurses mode did.
> - And it's in your panel: a GNOME panel plugin, also for Plasma and
>   Xfce.

## 1:30 Demo 1: Leap 16.0 → 16.1 (60 s)

**In the container's YAiST: the banner, Upgrade to 16.1.**

> A Leap 16.0 container. The banner says 16.1 is out.

**Show the card's commands, Confirm.** It asks again, without a snapshot.

> A container has no snapshots, so YAiST says there's no way back and asks
> once more. On a real system it takes a snapshot first.

**It runs. Accept *What's new*.**

> While it upgrades: the release notes that concern this system, its
> hardware, desktop and packages, not all 107 of them. Repositories
> switched for you, nothing to look up. We don't need to wait for the
> rest: it just keeps going.

**Leave it running; don't come back to it.**

## 2:30 Demo 2: codecs (30 s)

**In the main window, type `my videos don't play`.**

> The most-asked question on any distribution forum. Packman codecs, via
> opi, a snapshot first, every command on the card, marked dangerous
> because it's a third-party repository. You could copy these and type
> them yourself. That's the point.

**Cancel.**

## 3:00 Demo 3: Rancher, from the panel (60 s)

**Double-click the YAiST logo in the top bar.**

> You don't even need the window: the panel plugin, yaist-applet. A
> small conversation opens right under the logo.

**Type `install rancher on this machine`, Confirm.**

> Rancher, single node, on Rancher Desktop. It takes a minute to come up…

**While it starts: switch to the handbook tab.**

## 3:40 The handbook (40 s)

> …so meanwhile, the handbook. Instructions and documentation are one
> thing: it's generated from the same actions YAiST runs, the commands in
> it are the ones on the cards, and the build fails when they drift apart.
> A change users can see doesn't merge without the handbook. HTML, PDF,
> EPUB.

**Back to the panel window: Rancher is up.**

> Address, user name and password, each with a Copy button.

## 4:20 Close (40 s)

> Leap, Tumbleweed, Slowroll, immutable Leap. Try the ready openSUSE image
> with GNOME, YAiST and the local model, or the packages from
> home:lkocman:YAiST. What we need most: run it on your hardware and tell
> us how it went. That's what turns a home project into an official one.
> Thanks!

---

## Don't forget

- Why: "When is YaST coming back?" at every news item and every booth.
- SMIT (F6) → SMAT, my rewrite for Solaris and Linux → YAiST, that tool in 2026.
- Every change: a card with its commands, waiting for you.
- GUI (egui, inspired by ArtCraft) and TUI (ratatui), same layout; the TUI works over SSH.
- The AI can only do what you could pick yourself.
- Local; no GPU needed; CPU mode sets up NVIDIA.
- The GNOME panel plugin (yaist-applet): ask from the top bar.
- Upgrade: release notes tailored to this system, seamless; no need to finish it.
- Forum research: 6,386 questions, 30 % + 32 %.
- The handbook: generated from the code, docs = instructions.
- Ask: run it on your hardware, report back.

## If something breaks live

- **The model is slow or down:** type the `/command` instead, e.g.
  `/media packman-codecs`. It's the same card without the AI, which proves
  the point anyway.
- **Rancher doesn't come up in time:** say "it takes a minute or two",
  move on, and show it at the end, or not at all.
- **The upgrade fails:** YAiST offers a bug report, but only if you decide
  to send it. That's a feature too.
