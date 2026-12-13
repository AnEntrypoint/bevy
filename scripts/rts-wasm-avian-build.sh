#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
out=${RTS_OUT:-/workspace/tmp/bevy/next/avian}
mkdir -p "$out"
echo TREE $(git rev-parse --short HEAD)
target=${AVIAN_TARGET_DIR:-target/wasm-avian}
CARGO_TARGET_DIR=$target cargo build --manifest-path wasm-avian/Cargo.toml --profile iterate --target wasm32-unknown-unknown > "$out/avian-cargo.log" 2>&1
rc=$?
echo AVIAN_CARGO_RC $rc
[ "$rc" = 0 ] || { tail -30 "$out/avian-cargo.log"; exit $rc; }
wasm=$target/wasm32-unknown-unknown/iterate/bevy_avian_wasm.wasm
node scripts/wasm-strip.cjs "$wasm" $target/avian.bindgen.wasm name
cli=target/tools-wasm/bin/wasm-bindgen
mkdir -p web/wasm-avian
"$cli" --target web --out-dir web/wasm-avian --out-name bevy-avian-wasm $target/avian.bindgen.wasm > "$out/bindgen.log" 2>&1
rc=$?
echo AVIAN_BINDGEN_RC $rc
exit $rc
