#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
ROOT=$PWD
OSC=${OSCRAFT_DIR:-$ROOT/../oscraft}
OUT=${HERO_OUT:-$ROOT/target/hero}
mkdir -p "$OUT"
PROBE="$OSC/rust/crates/web/tests/moba_probe.rs"
test -f "$PROBE" || { echo PROBE_MISSING; exit 1; }
sed -i 's/\.filter(|p| p\.2 == "base")/.filter(|p| p.2.starts_with("base_"))/' "$PROBE"
grep -c 'starts_with("base_")' "$PROBE"
cd "$OSC/rust" || exit 1
HERO_REPLAY_OUT="$OUT/hero-recording.txt" timeout 2400 cargo test -p web --test moba_probe records_a_match_with_heroes_abilities_and_items -- --nocapture > "$OUT/probe.log" 2>&1
rc=$?
echo HERO_PROBE_RC $rc
grep -E "HEROBASE|HEROWALK|HEROBUY|HEROREC|panicked|test result" "$OUT/probe.log" | cut -c1-240
exit $rc
