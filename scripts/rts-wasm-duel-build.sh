#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
out=${RTS_OUT:-/workspace/tmp/bevy/next/s3/duel}
mkdir -p "$out"
echo TREE $(git rev-parse --short HEAD)
CARGO_TARGET_DIR=target/wasm-duel cargo build --manifest-path wasm-duel/Cargo.toml --release --target wasm32-unknown-unknown > "$out/duel-cargo.log" 2>&1
rc=$?
echo DUEL_CARGO_RC $rc
if [ "$rc" != 0 ]; then echo DUEL_BUILD_DONE $rc; exit $rc; fi
wasm=target/wasm-duel/wasm32-unknown-unknown/release/bevy_duel_wasm.wasm
ls -la "$wasm"
node scripts/wasm-strip.cjs "$wasm" target/wasm-duel/duel.bindgen.wasm name
cli=target/tools-wasm/bin/wasm-bindgen
mkdir -p web/wasm-duel
"$cli" --target web --out-dir web/wasm-duel --out-name bevy-duel-wasm target/wasm-duel/duel.bindgen.wasm > "$out/bindgen.log" 2>&1 &
bg=$!
peak=0
while kill -0 "$bg" 2>/dev/null; do
  rss=$(awk '/VmRSS/ {print $2}' "/proc/$bg/status" 2>/dev/null)
  [ "${rss:-0}" -gt "$peak" ] && peak=$rss
  sleep 0.2
done
wait "$bg"
brc=$?
echo DUEL_BINDGEN_RC $brc
echo DUEL_BINDGEN_PEAK_KB $peak
if [ "$brc" = 0 ]; then bash scripts/duel-inputs-hash.sh > web/wasm-duel/build-inputs.sha; fi
echo DUEL_BUILD_DONE $brc
