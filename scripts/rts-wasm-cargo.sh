#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
out=${RTS_OUT:-/workspace/tmp/bevy/next/s3/capture}
mkdir -p "$out"
echo TREE $(git rev-parse --short HEAD)
echo CARGO_START $(date +%H:%M:%S)
CARGO_TARGET_DIR=target/wasm-rts cargo build --manifest-path wasm-rts/Cargo.toml --release --target wasm32-unknown-unknown > "$out/rts-cargo.log" 2>&1
rc=$?
echo CARGO_END $(date +%H:%M:%S)
ls -la target/wasm-rts/wasm32-unknown-unknown/release/bevy_rts_wasm.wasm 2>&1
echo RTS_CARGO_RC $rc
