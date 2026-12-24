#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
out=${1:-target/spawn-physics-engine}
cli=${WASM_BINDGEN:-target/tools-wasm/bin/wasm-bindgen}
binaryen=target/tools-wasm/binaryen
[ -f tools/spawn-physics/Cargo.lock ] || cp wasm-spawn/Cargo.lock tools/spawn-physics/Cargo.lock
CARGO_TARGET_DIR=target/spawn-physics cargo build --manifest-path tools/spawn-physics/Cargo.toml --release --target wasm32-unknown-unknown
"$cli" --target web --out-dir "$out" --out-name jayzee_spawn target/spawn-physics/wasm32-unknown-unknown/release/spawn_physics.wasm
"$binaryen/bin/wasm-opt" -O3 -g --enable-bulk-memory --enable-reference-types --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals --enable-multivalue --enable-simd "$out/jayzee_spawn_bg.wasm" -o "$out/jayzee_spawn_bg.wasm"
WASM_STRIP_SAVE_NAMES="$out/jayzee_spawn.names" node scripts/wasm-strip.cjs "$out/jayzee_spawn_bg.wasm" "$out/jayzee_spawn_bg.wasm" name
ls -l "$out"
