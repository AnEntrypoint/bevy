#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
target=${1:-HEAD}
out=${2:-/workspace/tmp/bevy/next/terrain-holes}
if [ -f "$target/.complete" ]; then
  build=$target
else
  sha=$(git rev-parse "$target") || exit 2
  cache_root=${WASM_CACHE:-/workspace/tmp/bevy/next/planet-wasm-cache}
  wasm_inputs="src assets wasm-viewer Cargo.toml Cargo.lock vendor scripts/build-wasm.sh scripts/wasm-strip.cjs scripts/wasm-glue-labels.cjs web/wasm-index.html web/wasm-boot.js web/pump-worker.js web/favicon.svg web/inspector.js web/status.json"
  build=${FAST_WASM_DIR:-}
  if [ -z "$build" ]; then
    for d in "$cache_root"/*/; do
      [ -f "$d/.complete" ] && [ -f "$d/built" ] || continue
      b=$(cat "$d/built")
      if git cat-file -e "$b^{commit}" 2>/dev/null && git diff --quiet "$b" "$sha" -- $wasm_inputs; then build=${d%/}; break; fi
    done
  fi
  if [ -z "$build" ]; then
    found=$(gh run list --workflow planet-wasm.yml --branch main --limit 300 --json databaseId,headSha,conclusion -q '.[] | select(.conclusion=="success") | [.databaseId, .headSha] | @tsv' | while IFS=$'\t' read -r id built; do
      if git cat-file -e "$built^{commit}" 2>/dev/null && git diff --quiet "$built" "$sha" -- $wasm_inputs; then echo "$id $built"; break; fi
    done)
    [ -n "$found" ] || { echo "TERRAIN-HOLES FAIL no planet-wasm artifact for $sha"; exit 1; }
    build="$cache_root/${found%% *}"
    if [ ! -f "$build/.complete" ]; then
      rm -rf "$build" && mkdir -p "$build"
      gh run download "${found%% *}" -n planet-wasm -D "$build" && echo "${found##* }" > "$build/built" && touch "$build/.complete"
    fi
  fi
fi
max_fraction=${TERRAIN_HOLES_MAX_FRACTION:-0.05}
rm -rf "$out"
mkdir -p "$out/shots"
pages=""
for query in ${TERRAIN_HOLES_SCENARIOS:-plain=1 pose=flight\&still=1\&atlas=1 pose=cruise\&still=1 pose=forest\&still=1\&turn=3}; do
  pages="$pages page@scan:$query"
done
PRESENT_FLOOR_BUILDS="scan=$build" FAST_WASM_DIR="$build" PRESENT_FLOOR_PROBE=scripts/lib/holes-probe.js PRESENT_FLOOR_SHOT_DIR="$out/shots" PRESENT_FLOOR_HOLD_MS="${TERRAIN_HOLES_HOLD_MS:-36000}" PRESENT_FLOOR_SETTLE_MS="${TERRAIN_HOLES_WARMUP_MS:-5000}" PRESENT_FLOOR_PAGES="$pages" bash scripts/check-present-floor.sh "$(git rev-parse HEAD)" "$out/run" > /dev/null 2>&1
node -e '
const fs = require("fs");
const [summary, limit] = [process.argv[1], Number(process.argv[2])];
const lines = fs.readFileSync(summary, "utf8").split("\n").filter((l) => l.startsWith("PRESENT-FLOOR "));
let failed = 0;
for (const line of lines) {
  const at = line.indexOf("{");
  let result = null;
  try { result = at < 0 ? null : JSON.parse(line.slice(at)); } catch (error) {}
  const name = line.split(" ").slice(1, 3).join(" ");
  const why = !result ? "no result" : result.panic ? "panic: " + String(result.panic).split("\n")[0] : !result.ready ? "no app-ready" : !result.published ? "the page publishes no hole count" : result.counted === 0 ? "no samples after the warm-up" : (result.sustained ?? result.worst) > limit ? "visible hole fraction " + (result.sustained ?? result.worst) + " held over three samples, over " + limit + " (worst " + result.worst + ", mean " + result.mean + ", most live " + result.mostLive + ")" : null;
  failed += why ? 1 : 0;
  console.log((why ? "TERRAIN-HOLES FAIL " : "TERRAIN-HOLES PASS ") + name + (why ? " " + why : " sustained " + (result.sustained ?? result.worst) + " worst " + result.worst + " mean " + result.mean + " over " + result.counted + " samples, most live " + result.mostLive));
}
if (lines.length === 0) { console.log("TERRAIN-HOLES FAIL no results"); process.exit(1); }
process.exit(failed ? 1 : 0);
' "$out/run/summary.txt" "$max_fraction"
