#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
out=${RTS_OUT:-/workspace/tmp/bevy/next/game}
profile=${GAME_PROFILE:-iterate}
mkdir -p "$out" web/game
echo TREE $(git rev-parse --short HEAD) PROFILE $profile
CARGO_TARGET_DIR=target/wasm-rts cargo build --manifest-path wasm-game/Cargo.toml --profile "$profile" --target wasm32-unknown-unknown > "$out/game-cargo.log" 2>&1
rc=$?
echo GAME_CARGO_RC $rc
[ "$rc" = 0 ] || { tail -30 "$out/game-cargo.log"; exit $rc; }
wasm=target/wasm-rts/wasm32-unknown-unknown/$profile/bevy_game_wasm.wasm
target/tools-wasm/bin/wasm-bindgen --target web --out-dir web/game --out-name bevy-game-wasm "$wasm" > "$out/game-bindgen.log" 2>&1
brc=$?
echo GAME_BINDGEN_RC $brc
ls -l web/game/bevy-game-wasm_bg.wasm 2>&1 | tail -1
exit $brc
