#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
out=${RTS_OUT:-/workspace/tmp/bevy/next/game}
profile=${GAME_PROFILE:-iterate}
renderers=${GAME_RENDERERS:-webgpu bare webgl2}
cli=target/tools-wasm/bin/wasm-bindgen
binaryen=target/tools-wasm/binaryen
if [ "$profile" = release ]; then opt_level=${GAME_OPT_LEVEL:-O3}; else opt_level=${GAME_OPT_LEVEL:-none}; fi
built=target/wasm-rts/wasm32-unknown-unknown/$profile
mkdir -p "$out" web/game
echo TREE $(git rev-parse --short HEAD) PROFILE $profile RENDERERS $renderers OPT $opt_level
if [ "$opt_level" != none ] && [ ! -x "$binaryen/bin/wasm-opt" ]; then
  mkdir -p "$binaryen"
  curl -sSfL "https://github.com/WebAssembly/binaryen/releases/download/version_124/binaryen-version_124-x86_64-linux.tar.gz" | tar -xz -C "$binaryen" --strip-components=1 || exit 1
fi

shrink() {
  local wasm=$1 names=$2
  "$binaryen/bin/wasm-opt" "-$opt_level" -g --enable-bulk-memory --enable-reference-types --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals --enable-multivalue --enable-simd "$wasm" -o "$wasm" || return 1
  WASM_STRIP_SAVE_NAMES="$names" node scripts/wasm-strip.cjs "$wasm" "$wasm" name
}

build() {
  local renderer=$1 feature name draws drawn rc
  case "$renderer" in
    webgpu) feature=planet; name=bevy-game-wasm; draws=webgpu ;;
    bare) feature=gpu; name=bevy-game-bare; draws=webgpu ;;
    webgl2) feature=gl; name=bevy-game-gl; draws=webgl2 ;;
    *) echo "GAME_RENDERER_UNKNOWN $renderer"; return 2 ;;
  esac
  rm -f "$built/bevy_game_wasm.wasm" "$built"/deps/bevy_game_wasm*.wasm
  CARGO_TARGET_DIR=target/wasm-rts cargo build --manifest-path wasm-game/Cargo.toml --profile "$profile" --target wasm32-unknown-unknown --no-default-features --features "$feature" > "$out/game-cargo-$renderer.log" 2>&1
  rc=$?
  echo "GAME_CARGO_RC $renderer $rc"
  [ "$rc" = 0 ] || { tail -30 "$out/game-cargo-$renderer.log"; return $rc; }
  "$cli" --target web --out-dir web/game --out-name "$name" "$built/bevy_game_wasm.wasm" > "$out/game-bindgen-$renderer.log" 2>&1
  rc=$?
  echo "GAME_BINDGEN_RC $renderer $rc"
  [ "$rc" = 0 ] || { tail -30 "$out/game-bindgen-$renderer.log"; return $rc; }
  if grep -q requestAdapter "web/game/$name.js"; then drawn=webgpu; else drawn=webgl2; fi
  [ "$drawn" = "$draws" ] || { echo "GAME_RENDERER_WRONG $name.js was built for $drawn, not $draws"; return 1; }
  if [ "$draws" = webgpu ]; then node scripts/wasm-glue-labels.cjs "web/game/$name.js" || return 1; fi
  if [ "$opt_level" != none ]; then
    shrink "web/game/${name}_bg.wasm" "$out/$name.names" || { echo "GAME_SHRINK_FAILED $renderer"; return 1; }
  fi
  ls -l "web/game/${name}_bg.wasm"
}

pack_planet() {
  local packs
  packs=$(mktemp -d) || return 1
  node scripts/pack-planet-assets.cjs assets/planet "$packs" || return 1
  gzip -9 -n -c "$packs/planet-terrain.bin" > web/game/planet-terrain.gz.bin || return 1
  rm -rf "$packs" web/game/planet-trees.gz.bin
  cp web/planet-host.mjs web/pump-worker.js web/game/
}

for renderer in $renderers; do
  build "$renderer" || exit $?
  [ "$renderer" != webgpu ] || pack_planet || { echo "GAME_PLANET_PACK_FAILED"; exit 1; }
done
rm -rf web/game/packs
for pack in moba bota; do
  mkdir -p "web/game/packs/$pack"
  cp "testdata/$pack/$pack.osdt" "testdata/$pack/attr_rules.txt" "web/game/packs/$pack/" || exit 1
done
node scripts/game-sizes.mjs web/game
