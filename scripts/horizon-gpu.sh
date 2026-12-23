#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
out=${HORIZON_OUT:-/workspace/tmp/bevy/next/horizon-gpu}
mkdir -p "$out"
export PKG_CONFIG_PATH=/data/workspace/tmp/alsa-local/pkgconfig
cargo=/data/cache/cargo/bin/cargo
: > "$out/summary.txt"
for t in the_pipeline_compiles_and_the_sky_matches_the_cpu_twin \
  the_gpu_transmittance_lookup_equals_the_cpu_table_lookup \
  the_gpu_scattering_lookup_equals_the_cpu_table_lookup \
  the_gpu_aerial_perspective_march_equals_the_cpu_twin \
  the_gpu_sky_radiance_equals_the_cpu_twin_before_the_display_curve_at_ground_high_and_orbit_poses \
  the_gpu_forward_display_curve_equals_the_tonemap_twin_on_a_colour_gradient; do
  timeout 1200 "$cargo" test -p jayzee-planet --lib --features physics,living "$t" -- --nocapture > "$out/$t.txt" 2>&1
  rc=$?
  ran=$(grep -oE "[0-9]+ passed" "$out/$t.txt" | tail -1)
  echo "$t exit=$rc $ran" >> "$out/summary.txt"
  [ "$rc" -eq 0 ] && [ -n "$ran" ] && [ "${ran%% *}" -ge 1 ] || echo "$t NOT_RUN" >> "$out/summary.txt"
done
echo DONE >> "$out/summary.txt"
