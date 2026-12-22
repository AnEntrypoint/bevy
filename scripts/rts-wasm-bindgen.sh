#!/usr/bin/env bash
bash "$(dirname "$0")/prune-target.sh" > /dev/null 2>&1 || true
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
oscraft=${OSCRAFT_DIR:-/workspace/oscraft}
pack=${OSCRAFT_PACK_REV:-d8e0e3a09c54f413cf8bfe56c44aee17b053e3cb}
out=${RTS_OUT:-/workspace/tmp/bevy/next/s3/capture}
mkdir -p "$out"
tree=$(git rev-parse --short HEAD)
rm -f "$out/wasm-ready"
wasm=target/wasm-rts/wasm32-unknown-unknown/${RTS_PROFILE:-iterate}/bevy_rts_wasm.wasm
test -f "$wasm" || { echo BINDGEN_REFUSED no wasm built; exit 3; }
echo TREE $tree
echo WASM_BYTES $(stat -c %s "$wasm")
node scripts/wasm-strip.cjs "$wasm" target/wasm-rts/bevy-rts.bindgen.wasm name
echo BINDGEN_INPUT_BYTES $(stat -c %s target/wasm-rts/bevy-rts.bindgen.wasm)
node scripts/wasm-sections.cjs target/wasm-rts/bevy-rts.bindgen.wasm
cli=target/tools-wasm/bin/wasm-bindgen
if [ ! -x "$cli" ]; then cargo install wasm-bindgen-cli --version 0.2.129 --offline --locked --root target/tools-wasm; fi
mkdir -p web/wasm-rts
"$cli" --target web --out-dir web/wasm-rts --out-name bevy-rts-wasm target/wasm-rts/bevy-rts.bindgen.wasm > "$out/bindgen.log" 2>&1 &
bg=$!
peak=0
while kill -0 "$bg" 2>/dev/null; do
  rss=$(awk '/VmRSS/ {print $2}' "/proc/$bg/status" 2>/dev/null)
  [ "${rss:-0}" -gt "$peak" ] && peak=$rss
  sleep 0.2
done
wait "$bg"
rc=$?
echo BINDGEN_RC $rc
echo BINDGEN_PEAK_KB $peak
mkdir -p web/wasm-rts/assets/rts/models
for model in character-archer arc-warden-skinned tender-skinned pillar-obelisk; do
  cp "target/gltf-cache-rgba8/$model.glb" web/wasm-rts/assets/rts/models/ || rc=1
done
mkdir -p web/wasm-rts/assets/rts/textures web/wasm-rts/assets/rts/models/Textures
for layer in grass.jpg grass_b_256.jpg lane_earth_256.jpg rock024_color.jpg; do git -C "$oscraft" show "$pack":scenarios/duel-routes/assets/textures/$layer > web/wasm-rts/assets/rts/textures/$layer || rc=1; done
git -C "$oscraft" show "$pack":scenarios/duel-routes/assets/models/Textures/colormap.png > web/wasm-rts/assets/rts/models/Textures/colormap.png || rc=1
if [ "$rc" = 0 ] && [ "$peak" -lt "${RTS_BINDGEN_LIMIT_KB:-1500000}" ]; then echo "$tree" > "$out/wasm-ready"; echo BINDGEN_UNDER_LIMIT yes; else echo BINDGEN_UNDER_LIMIT no; fi
echo RTS_BINDGEN_DONE $rc
