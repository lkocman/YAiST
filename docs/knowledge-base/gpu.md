# AMD/Intel graphics, Mesa

Display, acceleration and freeze problems with AMD, Intel and NVIDIA graphics came up in 134 topics over the past two years.

## System Settings shows "llvmpipe" as the graphics processor. Is my GPU unused?

On a Tumbleweed laptop with Radeon graphics, Plasma's About page listed llvmpipe (software rendering). Checking the real renderer showed the GPU working:

```sh
glxinfo | grep 'OpenGL renderer string'
```

It printed `AMD Radeon Graphics (radeonsi, ...)`, and `amdgpu_top` showed load while playing video: the extra software device is normal. The black lock and login screen were another problem. On an Intel Lunar Lake laptop (Intel Arc, `xe` driver) the same llvmpipe line appeared, with no solution in that thread; compare with the next question.

In YAiST: "Troubleshoot → Collect logs logs (Graphics)" shows driver messages, `lspci -k` and the session type.

Threads: [Not using hardware acceleration on integrated AMD](https://forums.opensuse.org/t/190647), [KDE not using my Intel Arc GPU](https://forums.opensuse.org/t/184684)

Confidence: medium (accepted, asker confirmed, trust level 1, Tumbleweed Dec 2025; the answer shows that the GPU is fine, not a fix); reviewed: no

## How do I get OpenCL and video decoding on an Intel Arc GPU?

These packages are not always pulled in as dependencies. Install them: `intel-opencl` (check with `clinfo`), and for video `intel-media-driver` and `intel-vaapi-driver`. For Blender raytracing the poster needed Intel's Level Zero raytracing package and Blender from the vendor, because the openSUSE Blender lacks Level Zero. That last part was a year old and the package was removed from its source.

In YAiST: "Packages → Install" for the packages.

Threads: [KDE not using my Intel Arc GPU](https://forums.opensuse.org/t/184684)

Confidence: medium (accepted, asker confirmed, Tumbleweed 2025; the Blender part is outdated); reviewed: no

## The system freezes with "amdgpu: failed to reg_write_reg_wait" and "MES ring buffer is full" on kernel 6.18

On a Ryzen 8600G with Radeon 760M the machine froze completely on kernel 6.18.0 (Tumbleweed, December 2025) and only a hard reset helped. The reply: roll back to before 6.18. That is a workaround while the kernel bug is open; the thread does not say if a later kernel fixed it.

In YAiST: "Kernel and boot → Boot by default" to boot an older installed kernel, or "Snapshots → Roll back"; "Kernel and boot → Kernels" shows what is installed.

Threads: [System unusable / freeze amdgpu 6.18.0](https://forums.opensuse.org/t/190319)

Confidence: medium (accepted, trust level 3, asker confirmed, Tumbleweed Dec 2025; lowered because it is a kernel-specific workaround without a fix); reviewed: no

## Blender HIP does not see my RX 9070 XT even with ROCm installed

The answer says Tumbleweed has no official ROCm build and points to a Reddit fix without giving it.

What people tried: installing ROCm from the repositories; a workaround from Reddit that the thread does not repeat. Open.

In YAiST: not yet.

Threads: [HIP GPU not recognized even with ROCm](https://forums.opensuse.org/t/186723)

Confidence: low (accepted, but the answer is a pointer, Tumbleweed 2025); reviewed: no

## Hardware video acceleration in Firefox with an NVIDIA GeForce 16 series card, or SDDM with AMD + NVIDIA

For Firefox on a GTX 16 series the user could not find `nvidia-vaapi-driver` in the Tumbleweed repositories and built it from source (NVDEC based). For a hybrid laptop (AMD iGPU + NVIDIA) with a black screen and mouse at the SDDM login, the poster used GDM with the display mode set to dynamic: GNOME login worked, KDE login did not, and the thread shows only machine-generated suggestions.

What people tried: compiling nvidia-vaapi-driver; setting the firmware display mode to dGPU (high power use) or dynamic; GDM instead of SDDM. Both open.

In YAiST: "AI assistant → Set up" installs the NVIDIA driver and switcheroo-control for two-GPU computers; "Troubleshoot → Collect logs logs (Graphics)".

Threads: [Hardware video acceleration in Firefox, GeForce 16](https://forums.opensuse.org/t/183970), [SDDM and AMD + NVIDIA GPU](https://forums.opensuse.org/t/195987)

Confidence: low (accepted, but self-answers and untested suggestions, Tumbleweed 2025 and 2026); reviewed: no
