#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
echo TREE $(git rev-parse --short HEAD)
CARGO_TARGET_DIR=target/wasm-viewer cargo check --manifest-path wasm-rts/Cargo.toml --target wasm32-unknown-unknown > /workspace/tmp/bevy/next/s3/rts-check.out 2>&1
rc=$?
grep -E '^(error|warning: unused)' -A6 /workspace/tmp/bevy/next/s3/rts-check.out | head -120 | cut -c1-220
echo RTS_CHECK_RC $rc
