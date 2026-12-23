#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
out=${DIAG_OUT:-/workspace/tmp/bevy/next/radiance-diagnose}
mkdir -p "$out"
export PKG_CONFIG_PATH=/data/workspace/tmp/alsa-local/pkgconfig
timeout 1200 /data/cache/cargo/bin/cargo test -p jayzee-planet --lib --features physics,living the_gpu_sky_radiance_equals_the_cpu_twin -- --nocapture > "$out/run.txt" 2>&1
echo "exit=$?" > "$out/summary.txt"
grep -E "pixel \(|pixels outside|test result" "$out/run.txt" >> "$out/summary.txt"
echo DONE >> "$out/summary.txt"
