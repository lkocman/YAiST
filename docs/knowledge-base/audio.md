# Sound and Bluetooth

Missing or broken sound, and games or VPN clients that fail on Tumbleweed, came up in 211 topics over the past two years.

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
