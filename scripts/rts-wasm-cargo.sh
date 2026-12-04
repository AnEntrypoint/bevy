#!/usr/bin/env bash
bash "$(dirname "$0")/prune-target.sh" > /dev/null 2>&1 || true
set -uo pipefail
export CARGO_BUILD_JOBS=${RTS_JOBS:-2}
cd "$(dirname "$0")/.." || exit 2
out=${RTS_OUT:-/workspace/tmp/bevy/next/s3/capture}
profile=${RTS_PROFILE:-release}
mkdir -p "$out"
echo TREE $(git rev-parse --short HEAD)
echo PROFILE $profile
echo CARGO_START $(date +%H:%M:%S)
CARGO_TARGET_DIR=target/wasm-rts cargo build --manifest-path wasm-rts/Cargo.toml --profile "$profile" --target wasm32-unknown-unknown > "$out/rts-cargo.log" 2>&1
rc=$?
echo CARGO_END $(date +%H:%M:%S)
ls -la target/wasm-rts/wasm32-unknown-unknown/$profile/bevy_rts_wasm.wasm 2>&1
echo RTS_CARGO_RC $rc
exit $rc
