# Sound and Bluetooth

Missing or broken sound, and games or VPN clients that fail on Tumbleweed, came up in 233 topics over the past two years.

## Steam games under Proton do not start on Tumbleweed ("pid != , skipping destruction (fork without exec)")

The terminal shows lines such as `ERROR: ld.so: object '.../gameoverlayrenderer.so' from LD_PRELOAD cannot be preloaded (wrong ELF class: ELFCLASS32)` and the game never opens. The accepted answer points to the openSUSE wiki page for SELinux common issues, the section "Steam Proton, Bottles, WINE, Lutris, not working": on openSUSE SELinux can block these programs. Read that section and apply the gaming policy it describes. Look for denials to confirm.

In YAiST: "Gaming & media → Set up" with item selinux (the gaming policy), or "Set up gaming" for everything; "SELinux → Recent denials" to confirm.

Threads: [Proton error, fork without exec](https://forums.opensuse.org/t/183437)

Confidence: medium (accepted, 1 like, asker confirmed, Tumbleweed 2025; the answer is a link, not steps); reviewed: no

## There is no sound from the laptop speakers, only over HDMI (cs35l41-hda "Failed waiting for CS35L41_PUP_DONE_MASK")

On a laptop with kernel 6.14 and 6.15 the internal speakers did not work, while an external monitor gave sound. A moderator-level reply suggested, untested: switch off Windows "fast startup" when dual booting, then do a full shutdown. If that does not help, reload the sound driver and restart PipeWire:

```sh
sudo rmmod snd_hda_intel && sudo modprobe snd_hda_intel && systemctl --user restart pipewire.service pipewire-pulse.service wireplumber.service
```

The poster marked the thread solved, but the thread does not say which of these worked.

In YAiST: "Troubleshoot → Collect logs logs (Sound)" saves PipeWire, card and kernel messages for a bug report.

Threads: [No internal sound, HDMI works](https://forums.opensuse.org/t/185593)

Confidence: medium (accepted, answered by staff, 1 like, asker confirmed, Tumbleweed 2025; lowered because the answer is untested and does not say what fixed it); reviewed: no

## Sound stops after some time, nothing plays on any output. What should I check?

In one case, after reinstalling PipeWire, Jack and PulseAudio and booting an old snapshot made no difference, the cause was hardware: the motherboard's line-out jack was loose (wiggling the cable made sound come back), while HDMI output was fine. Try another output or cable before changing software.

In YAiST: "Troubleshoot → Collect logs logs (Sound)" for PipeWire's state (`wpctl status`) and the cards.

Threads: [No sound Tumbleweed recurring issue](https://forums.opensuse.org/t/181932)

Confidence: medium (accepted, asker confirmed, trust level 1, Tumbleweed 2025; hardware cause specific to one machine); reviewed: no

## A loopback from a USB turntable or microphone screeches. How do I fix it?

`pactl load-module module-loopback latency_msec=1` caused a periodic screech after working for a while. A reply suggests PipeWire's own loopback with a 1 ms latency, which worked for them; it may depend on your input and output setup.

```sh
pw-loopback -l 1
```

In YAiST: not yet: no action for audio routing. "Troubleshoot → Collect logs logs (Sound)" shows the PipeWire graph.

Threads: [Screeching audio when using loopback](https://forums.opensuse.org/t/187119)

Confidence: medium (accepted, 2 likes, Tumbleweed 2025; lowered because the reply says it "seems to work" and the asker did not confirm); reviewed: no

## Proton VPN opens but cannot connect on Tumbleweed

The app starts but shows "something went wrong" when connecting; the terminal shows warnings such as "Split tunneling backend not found". The only answer points to openSUSE bug 1253255, so it is a packaging problem tracked there.

What people tried: running the app from a terminal to read its log, then filing and following the bug.

In YAiST: "Community → Report a problem" prepares a bug report; not yet: an action to fix it.

Threads: [Proton VPN issue when trying to connect](https://forums.opensuse.org/t/189678)

Confidence: low (accepted, trust level 2, but the answer is only a bug link; Tumbleweed 2025); reviewed: no
