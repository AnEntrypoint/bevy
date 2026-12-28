#!/usr/bin/env bash
bash "$(dirname "$0")/prune-target.sh" > /dev/null 2>&1 || true
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
profile=${WASM_PROFILE:-release}
out="${WASM_OUT:-$root/web/wasm}"
cli="$root/target/tools-wasm/bin/wasm-bindgen"
opt_level=${WASM_OPT_LEVEL:-O3}
binaryen="$root/target/tools-wasm/binaryen"
if [ "$opt_level" != none ] && [ ! -x "$binaryen/bin/wasm-opt" ]; then
  mkdir -p "$binaryen"
  curl -sSfL "https://github.com/WebAssembly/binaryen/releases/download/version_124/binaryen-version_124-x86_64-linux.tar.gz" | tar -xz -C "$binaryen" --strip-components=1
fi
if [ ! -x "$cli" ]; then
  cargo install wasm-bindgen-cli --version 0.2.129 --offline --locked --root "$root/target/tools-wasm"
fi
export CARGO_TARGET_DIR="$root/target/wasm-viewer"
if [ "$profile" = release ]; then
  cargo build --manifest-path "$root/wasm-viewer/Cargo.toml" --release --target wasm32-unknown-unknown --locked ${WASM_FEATURES:+--features "$WASM_FEATURES"}
  wasm="$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/bevy_jayzee_wasm.wasm"
else
  cargo build --manifest-path "$root/wasm-viewer/Cargo.toml" --target wasm32-unknown-unknown --locked ${WASM_FEATURES:+--features "$WASM_FEATURES"}
  wasm="$CARGO_TARGET_DIR/wasm32-unknown-unknown/debug/bevy_jayzee_wasm.wasm"
fi
test -f "$wasm"
mkdir -p "$out"
stripped="${wasm%.wasm}.bindgen.wasm"
node "$root/scripts/wasm-strip.cjs" "$wasm" "$stripped"
"$cli" --target web --out-dir "$out" --out-name bevy-jayzee-wasm "$stripped"
if [ "$opt_level" != none ]; then
  "$binaryen/bin/wasm-opt" "-$opt_level" -g --enable-bulk-memory --enable-reference-types --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals --enable-multivalue "$out/bevy-jayzee-wasm_bg.wasm" -o "$out/bevy-jayzee-wasm_bg.wasm"
fi
WASM_STRIP_SAVE_NAMES="$out/bevy-jayzee-wasm.names" node "$root/scripts/wasm-strip.cjs" "$out/bevy-jayzee-wasm_bg.wasm" "$out/bevy-jayzee-wasm_bg.wasm" name
node "$root/scripts/wasm-glue-labels.cjs" "$out/bevy-jayzee-wasm.js"
cp "$root/web/wasm-index.html" "$out/index.html"
cp "$root/web/wasm-boot.js" "$out/wasm-boot.js"
cp "$root/web/planet-host.mjs" "$out/planet-host.mjs"
cp "$root/web/planet-load.mjs" "$out/planet-load.mjs"
cp "$root/web/pump-worker.js" "$out/pump-worker.js"
cp "$root/web/planet-room.mjs" "$out/planet-room.mjs"
cp "$root/web/planet-sound.mjs" "$out/planet-sound.mjs"
rm -rf "$out/shell" "$out/vendor"
mkdir -p "$out/vendor"
cp -r "$root/web/shell" "$out/shell"
cp -r "$root/web/vendor/wireweave" "$root/web/vendor/xstate" "$root/web/vendor/nostr-tools" "$root/web/vendor/brotli-dec" "$out/vendor/"
node "$root/scripts/pack-planet-assets.cjs" "$root/assets/planet" "$out"
node "$root/scripts/ship-planet-files.cjs" "$out"
cp "$root/web/favicon.svg" "$out/favicon.svg"
rm -rf "$out/assets" && cp -r "$root/assets" "$out/assets"
cp "$root/web/inspector.js" "$out/inspector.js"
cp "$root/web/status.json" "$out/status.json" 2>/dev/null || printf '{"kind":"no-native-report"}\n' > "$out/status.json"
printf '{"kind":"wasm-build","profile":"%s","cli":"%s","output":"%s"}\n' "$profile" "$("$cli" --version)" "$out"
find "$out" -maxdepth 1 -type f -printf '%f %s bytes\n' | sort
sha256sum "$out"/*.wasm "$out"/*.js
