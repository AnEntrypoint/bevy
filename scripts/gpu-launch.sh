#!/usr/bin/env bash
# Launch a headed Chromium on the GPU the way playwriter-project does: gpu-chrome with its Chrome binary, the NVIDIA ICD and PRIME offload.
# usage: gpu-launch.sh <remote-debugging-port> <user-data-dir> [url]
set -u
port=${1:?port}; profile=${2:?profile}; url=${3:-about:blank}
icd=${GPU_CHROME_ICD:-/etc/vulkan/icd.d/nvidia_icd.json}
[ -e "$icd" ] || { echo "GPU_LAUNCH_REFUSED no ICD $icd" >&2; exit 3; }
export VK_ICD_FILENAMES=$icd GPU_CHROME_ICD=$icd DISPLAY=${DISPLAY:-:1}
export XAUTHORITY=${XAUTHORITY:-/data/cache/srt-desktop/instances/desk1/xauth}
case "$icd" in *nvidia*) export __NV_PRIME_RENDER_OFFLOAD=1 __GLX_VENDOR_LIBRARY_NAME=nvidia ;; esac
GPU_CHROME_BIN=${GPU_CHROME_BIN:-/usr/bin/chromium-browser} exec setsid dbus-run-session -- /data/cache/bin/gpu-chrome --no-sandbox --remote-debugging-port="$port" --user-data-dir="$profile" "$url"
