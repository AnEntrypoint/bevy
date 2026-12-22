#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
build=$1
out=${2:-/workspace/tmp/bevy/next/shader-keys-check}
HITCH_SCENARIOS="${SHADER_KEY_SCENARIOS:-first flight cruise turn}" bash scripts/hitch-scan.sh "$build" "$out" > /dev/null
node -e '
const fs = require("fs");
const out = process.argv[1];
const missing = new Set();
const recompiled = new Set();
const evictions = new Set();
const holes = [];
const overlaps = [];
const near = [];
let scans = 0;
for (const name of fs.readdirSync(out).filter((f) => f.endsWith(".json"))) {
  const scan = JSON.parse(fs.readFileSync(out + "/" + name, "utf8"));
  scans++;
  for (const key of scan.unlistedShaderKeys || []) missing.add(key);
  const terrain = scan.terrainHoles;
  if (terrain && terrain.published && !/^flight/.test(name) && (!terrain.nearPublished || terrain.nearStalled > 0)) near.push(name + (terrain.nearPublished ? " visible ground near the camera stayed coarse with nothing building or queued for it, three samples running (" + terrain.nearShort + " of " + terrain.nearSamples + " short)" : " publishes no near-ground level"));
  if (terrain && terrain.published && (!terrain.overlapsPublished || terrain.overlapping > 0)) overlaps.push(name + (terrain.overlapsPublished ? " drawn patches overlapped in " + terrain.overlapping + " samples (at most " + terrain.mostOverlaps + ")" : " publishes no overlap count"));
  if (terrain && terrain.published && (terrain.sustained ?? terrain.worst) !== null && (terrain.sustained ?? terrain.worst) > Number(process.env.TERRAIN_HOLES_MAX_FRACTION || 0.05)) holes.push(name + " visible hole fraction held over three samples " + (terrain.sustained ?? terrain.worst));
  for (const event of scan.shaderCacheEvents || []) {
    if (event.includes("\trecompiled\t")) recompiled.add(name + " " + event);
    if (event.includes("\tset again\t") || event.includes("\tremoved\t")) evictions.add(name + " " + event);
  }
}
if (!scans) { console.log("SHADER-KEYS FAIL no scan results in " + out); process.exit(1); }
for (const event of evictions) console.log("SHADER-CACHE EVICTION " + event);
if (near.length) { console.log("SCAN-GATE FAIL coarse near ground in " + near.length + " scans:"); for (const line of near) console.log(line); }
if (overlaps.length) { console.log("SCAN-GATE FAIL overlapping terrain in " + overlaps.length + " scans:"); for (const line of overlaps) console.log(line); process.exit(1); }
if (near.length) process.exit(1);
if (holes.length) { console.log("SCAN-GATE FAIL terrain holes in " + holes.length + " scans:"); for (const line of holes) console.log(line); process.exit(1); }
if (recompiled.size) { console.log("SHADER-KEYS FAIL " + recompiled.size + " shader sources were compiled twice:"); for (const event of recompiled) console.log(event); process.exit(1); }
if (missing.size) { console.log("SHADER-KEYS FAIL " + missing.size + " compiled shader keys are missing from crates/planet/src/planet_shader_keys.txt:"); for (const key of missing) console.log(key); process.exit(1); }
console.log("SHADER-KEYS PASS " + scans + " scans compiled only listed shader keys");
' "$out"
