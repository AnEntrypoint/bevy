#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
{ find src wasm-duel/src testdata/duel-routes -type f; for f in Cargo.toml Cargo.lock wasm-duel/Cargo.toml wasm-duel/Cargo.lock; do [ -f "$f" ] && echo "$f"; done; } | LC_ALL=C sort | xargs sha256sum | sha256sum | cut -c1-64
