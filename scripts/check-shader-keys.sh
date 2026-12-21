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
let scans = 0;
for (const name of fs.readdirSync(out).filter((f) => f.endsWith(".json"))) {
  const scan = JSON.parse(fs.readFileSync(out + "/" + name, "utf8"));
  scans++;
  for (const key of scan.unlistedShaderKeys || []) missing.add(key);
}
if (!scans) { console.log("SHADER-KEYS FAIL no scan results in " + out); process.exit(1); }
if (missing.size) { console.log("SHADER-KEYS FAIL " + missing.size + " compiled shader keys are missing from src/planet_shader_keys.txt:"); for (const key of missing) console.log(key); process.exit(1); }
console.log("SHADER-KEYS PASS " + scans + " scans compiled only listed shader keys");
' "$out"
