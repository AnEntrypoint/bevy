#!/usr/bin/env bash
part=${1:?usage: window-planet-stage5.sh unit|capture|seam|red}
log=target/witness/window-planet-stage5-$part.log
. /workspace/bevy/scripts/lib/window.sh
: > "$log"
case "$part" in
  unit) run launch-unit cargo test --bin bevy-jayzee -- default_launch_tests bench_planet; run planet-unit cargo test -p jayzee-planet --features physics,living --lib planet_poses ;;
  capture) run pose-capture cargo test --bin bevy-jayzee -- the_default_launch_passes_the_pose_captures --test-threads=1 ;;
  seam) run seam-unit cargo test --bin bevy-jayzee -- the_default_launch_registers_every_planet_plugin ;;
  red) mutants scripts/mutants/planet-s5-seam.tsv; mutants scripts/mutants/planet-s5-launch.tsv; mutants scripts/mutants/planet-s5-poses.tsv ;;
  *) echo "unknown part $part"; exit 2 ;;
esac
finish
