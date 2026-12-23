#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
sha=$(git rev-parse "${1:-HEAD}")
out=${2:-/workspace/tmp/bevy/next/default-page-${sha:0:7}}
mkdir -p "$out"
: > "$out/summary.txt"
pw=${PLAYWRITER_BIN:-/data/workspace/tools/gm/.gmnew/pw/bin/playwriter-project}
export PATH="$(dirname "$pw"):$PATH"
cache_root=${WASM_CACHE:-/workspace/tmp/bevy/next/planet-wasm-cache}
wasm_inputs="src crates/planet crates/world assets wasm-viewer Cargo.toml Cargo.lock vendor scripts/build-wasm.sh scripts/wasm-strip.cjs scripts/wasm-glue-labels.cjs scripts/pack-planet-assets.cjs web/wasm-index.html web/wasm-boot.js web/planet-host.mjs web/pump-worker.js web/favicon.svg web/inspector.js web/status.json"
dir=
if [ -n "${FAST_WASM_DIR:-}" ]; then dir=$FAST_WASM_DIR; fi
if [ -z "$dir" ]; then
  for d in "$cache_root"/*/; do
    [ -f "$d/.complete" ] && [ -f "$d/built" ] || continue
    b=$(cat "$d/built")
    if git cat-file -e "$b^{commit}" 2>/dev/null && git diff --quiet "$b" "$sha" -- $wasm_inputs; then dir=${d%/}; break; fi
  done
fi
if [ -z "$dir" ]; then
  found=$(gh run list --workflow planet-wasm.yml --limit 300 --json databaseId,headSha,conclusion -q '.[] | select(.conclusion=="success") | [.databaseId, .headSha] | @tsv' | while IFS=$'\t' read -r id built; do
    if git cat-file -e "$built^{commit}" 2>/dev/null && git diff --quiet "$built" "$sha" -- $wasm_inputs; then echo "$id $built"; break; fi
  done)
  [ -n "$found" ] || { echo "DEFAULT-PAGE-RESULT FAIL no planet-wasm artifact for $sha" | tee -a "$out/summary.txt"; exit 1; }
  dir="$cache_root/${found%% *}"
  if [ ! -f "$dir/.complete" ]; then
    rm -rf "$dir" && mkdir -p "$dir"
    gh run download "${found%% *}" -n planet-wasm -D "$dir" && echo "${found##* }" > "$dir/built" && touch "$dir/.complete"
  fi
fi
root=$(mktemp -d)
mkdir -p "$root/web"
ln -s "$dir" "$root/web/wasm"
[ -d "$dir/assets" ] || cp -r assets "$dir/assets"
port=${DEFAULT_PAGE_PORT:-9470}
while python3 -c 'import socket,sys; s=socket.socket(); s.bind(("127.0.0.1", int(sys.argv[1])))' "$port" 2>/dev/null; [ $? -ne 0 ]; do port=$((port + 1)); done
SERVE_ROOT="$root" PORT="$port" python3 scripts/serve-wasm.py > "$out/serve.log" 2>&1 &
srv=$!
trap 'kill $srv 2>/dev/null; rm -rf "$root"' EXIT
for _ in $(seq 60); do [ "$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$port/web/wasm/index.html")" = 200 ] && break; sleep 1; done
echo "DEFAULT-PAGE build=$(cat "$dir/built" 2>/dev/null) sha=$sha dir=$dir" >> "$out/summary.txt"
fail=0
for pair in "nvidia /usr/share/vulkan/icd.d/nvidia_icd.json /data/workspace/tmp/gate-nv-bevy" "amd /usr/share/vulkan/icd.d/radeon_icd.json /data/workspace/tmp/gate-amd-bevy"; do
  set -- $pair; gpu=$1; icd=$2; gate=$3
  [ -n "${DEFAULT_PAGE_GPUS:-}" ] && ! echo ",$DEFAULT_PAGE_GPUS," | grep -q ",$gpu," && continue
  PLAYWRITER_CLIENTLESS_MS=900000 PLAYWRITER_PROJECT_DIR="$gate" GPU_CHROME_ICD="$icd" PLAYWRITER_BROWSER_PATH=/data/cache/bin/chromium DISPLAY=:1.0 XAUTHORITY=/data/cache/srt-desktop/instances/desk1/xauth "$pw" start > /dev/null 2>&1 || true
  sleep 3
  sid=$(PLAYWRITER_PROJECT_DIR="$gate" "$pw" session 2>&1 | grep -o "Session [0-9]*" | grep -o "[0-9]*")
  shot="$out/default-$gpu.png"
  PLAYWRITER_PROJECT_DIR="$gate" SHOT="$shot" URL="http://127.0.0.1:$port/web/wasm/index.html" timeout 330 playwriter -s "$sid" --timeout 310000 -e "const probeEnv = $(SHOT="$shot" URL="http://127.0.0.1:$port/web/wasm/index.html" HOLD="${DEFAULT_PAGE_HOLD_MS:-60000}" node -e 'console.log(JSON.stringify({ SHOT: process.env.SHOT, URL: process.env.URL, DEFAULT_PAGE_HOLD_MS: process.env.HOLD }))');
$(cat scripts/lib/default-page-probe.js)" > "$out/probe-$gpu.txt" 2>&1
  line=$(grep -o 'RESULT {.*' "$out/probe-$gpu.txt" | head -1 | cut -c8-)
  verdict=$(node -e 'const r = JSON.parse(process.argv[1] || "{}"); const why = []; if (!r.ready) why.push("not app-ready"); if (r.panic) why.push("panic: " + r.panic.split("\n")[0]); if (r.unlistedShaderKeys && r.unlistedShaderKeys.length) why.push(r.unlistedShaderKeys.length + " shader keys missing from crates/planet/src/planet_shader_keys.txt: " + r.unlistedShaderKeys.join(" | ").slice(0, 400)); if (!(r.distinct >= 24)) why.push("distinct colours " + r.distinct); if (!(r.lumaStd >= 0.03)) why.push("luma std " + r.lumaStd); if (!(r.lowerDarkFraction < 0.5)) why.push("lower half near-black " + r.lowerDarkFraction); const budget = Number(process.env.DEFAULT_PAGE_DRAWN_BUDGET_MS || 0); if (budget > 0 && !(r.drawnMs !== null && r.drawnMs <= budget)) why.push("drawn at " + r.drawnMs + " ms after ready, budget " + budget); console.log(why.length ? "FAIL " + why.join("; ") : "PASS");' "$line" 2>&1)
  echo "DEFAULT-PAGE $gpu $verdict $line" >> "$out/summary.txt"
  case "$verdict" in PASS*) ;; *) fail=1 ;; esac
done
if [ "$fail" -eq 0 ]; then echo "DEFAULT-PAGE-RESULT PASS" >> "$out/summary.txt"; else echo "DEFAULT-PAGE-RESULT FAIL" >> "$out/summary.txt"; fi
cat "$out/summary.txt"
exit $fail
