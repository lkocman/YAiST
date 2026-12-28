#!/bin/bash
# Runs llama.cpp's server. The packaged llama-server (llamacpp with
# libggml-vulkan) comes first: it uses the host's Vulkan drivers, NVIDIA's
# included, and on computers with two GPUs it runs on the discrete one. Without it, the server runs in a rootless podman
# container, which only sees Mesa GPUs through /dev/dri. The model is
# downloaded on first start.
#
#   YAIST_MODEL      Hugging Face repo[:quant]  (default: Qwen3-4B-Instruct-2507 Q4_K_M)
#   YAIST_MODEL_FILE a GGUF file to serve instead, e.g. the one yaist-offline
#                    installs; needs the packaged llama-server
#   YAIST_LLM_ALIAS  the model name the server reports (default: YAIST_MODEL,
#                    or the file name)
#   YAIST_LLM_PORT   port on 127.0.0.1          (default: 8080)
#   YAIST_LLM_CTX    context size in tokens     (default: 32768; YAiST's tools
#                                                alone take about 12,000, so
#                                                keep it at 24576 or more)
#   YAIST_LLM_IMAGE  container image            (default: llama.cpp Vulkan build)
#   YAIST_LLM_PODMAN set to 1 to use the container even when llama-server is installed
#   YAIST_LLM_DEVICE auto, gpu or cpu           (default: auto)
#
# GPU layers are not set: llama-server's --fit (on by default) offloads as
# many as fit in the GPU's memory and keeps the rest on the CPU.
#
# CPU mode: without a usable discrete GPU (NVIDIA with its driver loaded, or
# an AMD card with its own memory) the model runs on the processor. llama.cpp
# would otherwise pick the integrated GPU, which is slower than the CPU on
# most laptops and sometimes fails. The alias gets "@cpu" so YAiST can show
# that it runs in CPU mode. YAIST_LLM_DEVICE=gpu overrides this, for example
# on strong integrated GPUs. Keep in step with crates/yaist-modules/src/assistant.rs.
#
# Two GPUs: the server gets the environment switcherooctl would give it for
# the discrete card (DRI_PRIME for Mesa, NVIDIA's PRIME offload variables),
# set here so switcheroo-control isn't needed. switcherooctl -g 1 isn't used:
# it means "not the default GPU", and on desktops the discrete card drives the
# screen and is the default, so it would pick the integrated one.
set -euo pipefail

MODEL="${YAIST_MODEL:-unsloth/Qwen3-4B-Instruct-2507-GGUF:Q4_K_M}"
PORT="${YAIST_LLM_PORT:-8080}"
CTX="${YAIST_LLM_CTX:-32768}"
# The KV cache in 8 bits (flash attention is needed for that): 32k tokens
# then take about the memory 16k took in 16 bits, ~2.3 GB for Qwen3-4B.
KV=(-fa on -ctk q8_0 -ctv q8_0)
IMAGE="${YAIST_LLM_IMAGE:-ghcr.io/ggml-org/llama.cpp:server-vulkan}"
MODEL_FILE="${YAIST_MODEL_FILE:-}"

if [ -n "$MODEL_FILE" ]; then
    # yaist-llm.service: a packaged model, nothing to download or cache.
    ALIAS="${YAIST_LLM_ALIAS:-$(basename "$MODEL_FILE" .gguf)}"
    server_args=(-m "$MODEL_FILE" --jinja -c "$CTX" "${KV[@]}" --cache-reuse 256)
else
    ALIAS="${YAIST_LLM_ALIAS:-$MODEL}"
    CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/yaist/models"
    mkdir -p "$CACHE"
    export LLAMA_CACHE="$CACHE"
    server_args=(-hf "$MODEL" --jinja -c "$CTX" "${KV[@]}" --cache-reuse 256)
fi

# A discrete GPU llama.cpp can use, as "<vendor> <PCI address>" ("amd
# 0000:03:00.0"; the vendor is nvidia or amd), or nothing. The first in PCI
# address order among cards the backend can use. The first argument is the
# sysfs root, the second selects native or Podman. Tests can pass a
# made-up sysfs tree instead of /sys.
usable_discrete_gpu() {
    local sys=${1:-/sys} backend=${2:-native} dev driver vram
    local LC_ALL=C # glob order: bytewise, like the Rust side's sort
    for dev in "$sys"/bus/pci/devices/*; do
        # Display controllers: VGA (0x0300), 3D (0x0302), other (0x0380).
        [[ $(cat "$dev/class" 2>/dev/null) == 0x03* ]] || continue
        driver=$(basename "$(readlink "$dev/driver" 2>/dev/null)")
        case $(cat "$dev/vendor" 2>/dev/null) in
        0x10de)
            # The container only sees Mesa GPUs. Keep looking for an AMD card.
            [ "$backend" = podman ] && continue
            # nouveau has no usable Vulkan on most cards
            [ "$driver" = nvidia ] && { echo "nvidia ${dev##*/}"; return; } ;;
        0x1002)
            # An APU reports only its small carve-out as VRAM.
            vram=$(cat "$dev/mem_info_vram_total" 2>/dev/null || echo 0)
            [ "$driver" = amdgpu ] && [ "$vram" -ge $((4 << 30)) ] && { echo "amd ${dev##*/}"; return; } ;;
        esac
    done
    return 0
}

backend=podman
if [ "${YAIST_LLM_PODMAN:-0}" != 1 ] && command -v llama-server >/dev/null; then
    backend=native
fi
read -r dgpu dgpu_pci <<<"$(usable_discrete_gpu /sys "$backend")" || true
case "${YAIST_LLM_DEVICE:-auto}" in
cpu) cpu=1 ;;
gpu) cpu=0 ;;
*) [ -n "$dgpu" ] && cpu=0 || cpu=1 ;;
esac
cpu_mode() {
    echo "llm-server: no usable discrete GPU, running the model on the CPU (slower; YAIST_LLM_DEVICE=gpu overrides)." >&2
    server_args+=(--device none)
    ALIAS="$ALIAS@cpu"
}

# The discrete GPU first, as switcherooctl would: Mesa's Vulkan device-select
# layer takes DRI_PRIME (and with FORCE_DEFAULT_DEVICE shows only that card),
# the NVIDIA layer hides the other GPUs. llama.cpp's Vulkan backend prefers
# discrete GPUs anyway; this keeps an integrated one out of the way.
gpu_env=()
case $dgpu in
nvidia) gpu_env=(__NV_PRIME_RENDER_OFFLOAD=1 __VK_LAYER_NV_optimus=NVIDIA_only __GLX_VENDOR_LIBRARY_NAME=nvidia) ;;
amd)
    slot=${dgpu_pci//[:.]/_}
    gpu_env=(DRI_PRIME="pci-$slot" MESA_VK_DEVICE_SELECT_FORCE_DEFAULT_DEVICE=1)
    ;;
esac

if [ "$backend" = native ]; then
    if [ "$cpu" = 1 ]; then
        cpu_mode
    elif [ -n "$dgpu" ]; then
        echo "llm-server: running the model on the $dgpu GPU at $dgpu_pci." >&2
        export "${gpu_env[@]}"
    fi
    exec llama-server "${server_args[@]}" --alias "$ALIAS" --host 127.0.0.1 --port "$PORT"
fi

if [ -n "$MODEL_FILE" ]; then
    echo "llm-server: YAIST_MODEL_FILE needs the packaged llama-server: sudo zypper install llamacpp" >&2
    exit 1
fi

gpu=()
if [ "$cpu" = 1 ]; then
    cpu_mode
elif [ -e /dev/dri ]; then
    gpu=(--device /dev/dri)
    if [ "$dgpu" = amd ]; then
        for e in "${gpu_env[@]}"; do gpu+=(-e "$e"); done
    fi
fi

exec podman run --rm --name yaist-llm \
    "${gpu[@]}" \
    --cap-drop all --security-opt no-new-privileges \
    -e LLAMA_CACHE=/models \
    -v "$CACHE":/models:Z \
    -p "127.0.0.1:$PORT:8080" \
    "$IMAGE" \
    "${server_args[@]}" --alias "$ALIAS" \
    --host 0.0.0.0 --port 8080
