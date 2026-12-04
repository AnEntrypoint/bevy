#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
{ find wasm-duel/src testdata/duel-routes testdata/stress-routes -type f; for f in wasm-duel/Cargo.toml wasm-duel/Cargo.lock scripts/rts-wasm-duel-build.sh; do [ -f "$f" ] && echo "$f"; done; } | LC_ALL=C sort | xargs sha256sum | sha256sum | cut -c1-64
