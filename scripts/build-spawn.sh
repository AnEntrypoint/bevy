#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
profile=${SPAWN_PROFILE:-iterate}
out=${SPAWN_OUT:-web/spawn/engine}
cli=${WASM_BINDGEN:-target/tools-wasm/bin/wasm-bindgen}
binaryen=target/tools-wasm/binaryen
if [ "$profile" = release ]; then level=${SPAWN_OPT_LEVEL:-O3}; else level=${SPAWN_OPT_LEVEL:-none}; fi
mkdir -p "$out"
CARGO_TARGET_DIR=target/wasm-spawn cargo build --manifest-path wasm-spawn/Cargo.toml --profile "$profile" --target wasm32-unknown-unknown
"$cli" --target web --out-dir "$out" --out-name spawn "target/wasm-spawn/wasm32-unknown-unknown/$profile/spawn_engine.wasm"
node scripts/wasm-glue-labels.cjs "$out/spawn.js"
if [ "$level" != none ]; then
  if [ ! -x "$binaryen/bin/wasm-opt" ]; then
    mkdir -p "$binaryen"
    curl -sSfL "https://github.com/WebAssembly/binaryen/releases/download/version_124/binaryen-version_124-x86_64-linux.tar.gz" | tar -xz -C "$binaryen" --strip-components=1
  fi
  "$binaryen/bin/wasm-opt" "-$level" -g --enable-bulk-memory --enable-reference-types --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals --enable-multivalue --enable-simd "$out/spawn_bg.wasm" -o "$out/spawn_bg.wasm"
  WASM_STRIP_SAVE_NAMES="$out/spawn.names" node scripts/wasm-strip.cjs "$out/spawn_bg.wasm" "$out/spawn_bg.wasm" name
fi
node scripts/spawn/engine-inputs.mjs > "$out/engine.inputs"
ls -l "$out/spawn.js" "$out/spawn_bg.wasm"
