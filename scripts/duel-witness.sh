#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
ROOT=$PWD
OSCRAFT=${OSCRAFT_DIR:-$ROOT/../oscraft}
D=${DUEL_DIR:-$ROOT/target/duel}
mkdir -p "$D"
rc_all=0
cargo build --bin bevy-jayzee > "$D/build.log" 2>&1
build_rc=$?
echo BUILD_RC $build_rc
if [ $build_rc -ne 0 ]; then
  tail -80 "$D/build.log"
  exit 1
fi
if true; then
  DUEL_TRACE_DIR=$D timeout 900 ./target/debug/bevy-jayzee duel-routes > "$D/witness.txt" 2>&1
  echo WITNESS_RC $?
  cat "$D/witness.txt"
  cargo test --bin bevy-jayzee duel_routes_server_tick_time -- --nocapture > "$D/tick-time.txt" 2>&1
  tick_rc=$?
  echo TICK_TIME_RC $tick_rc
  if [ $tick_rc -ne 0 ]; then tail -60 "$D/tick-time.txt"; rc_all=$tick_rc; fi
  grep S5_TICK_MS "$D/tick-time.txt" || true
  cd "$OSCRAFT/rust" || exit 1
  for s in 0 1 2; do
    CARGO_TARGET_DIR="$D/target-sim" TRACE_STEPS=$s TRACE_OUT="$D/sim-trace-$s.txt" timeout 900 cargo test -q -p replay --test mod_hosted_start_trace -- --ignored > "$D/sim-trace-$s.log" 2>&1
    sim_rc=$?
    echo SIM_TRACE_${s}_RC $sim_rc
    if [ $sim_rc -ne 0 ]; then rc_all=$sim_rc; fi
  done
  cd "$ROOT" || exit 1
  node scripts/compare-traces.mjs "$D/bevy-trace-0.txt" "$D/sim-trace-0.txt" "$D/bevy-trace-1.txt" "$D/sim-trace-1.txt" "$D/bevy-trace-2.txt" "$D/sim-trace-2.txt"
  compare_rc=$?
  echo COMPARE_RC $compare_rc
  if [ $compare_rc -ne 0 ]; then rc_all=$compare_rc; fi
fi
exit $rc_all