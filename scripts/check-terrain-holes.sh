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
  wasm_inputs="src assets wasm-viewer Cargo.toml Cargo.lock vendor scripts/build-wasm.sh scripts/wasm-strip.cjs scripts/wasm-glue-labels.cjs scripts/pack-planet-assets.cjs web/wasm-index.html web/wasm-boot.js web/pump-worker.js web/favicon.svg web/inspector.js web/status.json"
  build=${FAST_WASM_DIR:-}
  if [ -z "$build" ]; then
    for d in "$cache_root"/*/; do
      [ -f "$d/.complete" ] && [ -f "$d/built" ] || continue
      b=$(cat "$d/built")
      if git cat-file -e "$b^{commit}" 2>/dev/null && git diff --quiet "$b" "$sha" -- $wasm_inputs; then build=${d%/}; break; fi
    done
  fi
  if [ -z "$build" ]; then
    found=$(gh run list --workflow planet-wasm.yml --limit 300 --json databaseId,headSha,conclusion -q '.[] | select(.conclusion=="success") | [.databaseId, .headSha] | @tsv' | while IFS=$'\t' read -r id built; do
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
  pages="$pages page@scan:$query${TERRAIN_HOLES_QUERY:-}"
done
cat /proc/loadavg > "$out/load.txt"
PRESENT_FLOOR_BUILDS="scan=$build" FAST_WASM_DIR="$build" PRESENT_FLOOR_PROBE=scripts/lib/holes-probe.js PRESENT_FLOOR_SHOT_DIR="$out/shots" PRESENT_FLOOR_HOLD_MS="${TERRAIN_HOLES_HOLD_MS:-36000}" PRESENT_FLOOR_SETTLE_MS="${TERRAIN_HOLES_WARMUP_MS:-5000}" PRESENT_FLOOR_PAGES="$pages" bash scripts/check-present-floor.sh "$(git rev-parse HEAD)" "$out/run" > /dev/null 2>&1
cat /proc/loadavg >> "$out/load.txt"
node -e '
const fs = require("fs");
const [summary, limit] = [process.argv[1], Number(process.argv[2])];
const nearScenarios = (process.env.TERRAIN_NEAR_SCENARIOS || "plain=1 pose=cruise pose=forest").split(" ");
const nearChecked = (name) => nearScenarios.some((scenario) => name.includes(scenario));
const lines = fs.readFileSync(summary, "utf8").split("\n").filter((l) => l.startsWith("PRESENT-FLOOR "));
let failed = 0;
for (const line of lines) {
  const at = line.indexOf("{");
  let result = null;
  try { result = at < 0 ? null : JSON.parse(line.slice(at)); } catch (error) {}
  const name = line.split(" ").slice(1, 3).join(" ");
  const reasons = [];
  if (!result) reasons.push("no result");
  else if (result.panic) reasons.push("panic: " + String(result.panic).split("\n")[0]);
  else if (!result.ready) reasons.push("no app-ready");
  else {
    if (!result.published) reasons.push("the page publishes no hole count");
    if (!result.overlaps || !result.overlaps.published) reasons.push("the page publishes no overlap count");
    else if (result.overlaps.overlapping > 0) reasons.push("drawn patches overlapped a drawn ancestor in " + result.overlaps.overlapping + " of " + result.overlaps.samples + " samples (at most " + result.overlaps.most + " patches)");
    if (!result.near || !result.near.published) reasons.push("the page publishes no near-ground level");
    else if (nearChecked(name) && !result.near.samples) reasons.push("no near-ground samples after the warm-up");
    else if (nearChecked(name) && (result.near.stalledHeld ?? result.near.stalled) > 0) reasons.push("the visible ground nearest the camera stayed coarser than selected for three samples running with nothing building or queued that would finish it (stalled in " + result.near.stalled + ", short in " + result.near.short + " of " + result.near.samples + " samples, last drawn/expected " + result.near.levels.join(" ") + ")");
    if (result.published && result.counted === 0) reasons.push("no samples after the warm-up");
    else if (result.published && (result.sustained ?? result.worst) > limit) reasons.push("visible hole fraction " + (result.sustained ?? result.worst) + " held over three samples, over " + limit + " (worst " + result.worst + ", mean " + result.mean + ", most live " + result.mostLive + ")");
  }
  const why = reasons.length ? reasons.join("; ") : null;
  failed += why ? 1 : 0;
  console.log((why ? "TERRAIN-HOLES FAIL " : "TERRAIN-HOLES PASS ") + name + (why ? " " + why : " sustained " + (result.sustained ?? result.worst) + " worst " + result.worst + " mean " + result.mean + " over " + result.counted + " samples, no overlaps in " + result.overlaps.samples + ", near ground short in " + result.near.short + " of " + result.near.samples + " (held " + result.near.sustained + "), stalled in " + result.near.stalled + ", at most " + result.near.aheadMost + " builds ahead, " + result.near.built + " built" + ", most live " + result.mostLive));
}
if (lines.length === 0) { console.log("TERRAIN-HOLES FAIL no results"); process.exit(1); }
process.exit(failed ? 1 : 0);
' "$out/run/summary.txt" "$max_fraction"
counters=$?
horizon=0
if [ "${TERRAIN_HORIZON:-1}" != 0 ]; then
  python3 -I scripts/check-horizon.py "$out/shots" > "$out/horizon.txt" 2>&1
  horizon=$?
  sed 's/^HORIZON \(PASS\|FAIL\) /TERRAIN-HOLES \1 horizon /' "$out/horizon.txt"
fi
robust=0
if [ "${TERRAIN_ROBUSTNESS:-1}" != 0 ]; then
  bash scripts/check-robustness.sh "$build" "$out/robustness" > "$out/robustness.txt" 2>&1
  robust=$?
  grep '^ROBUSTNESS' "$out/robustness.txt" | cut -c1-400 | sed 's/^ROBUSTNESS \(PASS\|FAIL\) /TERRAIN-HOLES \1 robustness /' || echo "TERRAIN-HOLES FAIL robustness no result"
fi
[ "$counters" -eq 0 ] && [ "$horizon" -eq 0 ] && [ "$robust" -eq 0 ]
