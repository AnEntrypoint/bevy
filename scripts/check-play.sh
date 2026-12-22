#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
build=${1:?usage: check-play.sh <build dir> <out>}
out=${2:?out}
rm -rf "$out" && mkdir -p "$out/shots"
relay_port=${PLAY_RELAY_PORT:-9611}
PORT="$relay_port" node scripts/nostr-relay.cjs "$relay_port" > "$out/relay.log" 2>&1 &
relay=$!
trap 'kill $relay 2>/dev/null' EXIT
common="play=1&near=1&recordshaders=1"
pages=${PLAY_PAGES:-"page@play:$common&_scene=solo page@play:$common&_scene=pair&room=check&relay=ws://127.0.0.1:$relay_port"}
PRESENT_FLOOR_BUILDS="play=$build" FAST_WASM_DIR="$build" PRESENT_FLOOR_PROBE=scripts/lib/play-probe.js PRESENT_FLOOR_SHOT_DIR="$out/shots" PRESENT_FLOOR_PROBE_SECONDS=${PLAY_SECONDS:-900} PRESENT_FLOOR_PAGES="$pages" bash scripts/check-present-floor.sh HEAD "$out/run" > "$out/run.log" 2>&1
node -e '
const lines = require("fs").readFileSync(process.argv[1], "utf8").split("\n").filter((line) => line.startsWith("PRESENT-FLOOR "));
let failed = lines.length === 0;
if (failed) console.log("PLAY FAIL no results");
for (const line of lines) {
  const at = line.indexOf("{");
  let result = null;
  try { result = at < 0 ? null : JSON.parse(line.slice(at)); } catch (error) {}
  const name = result ? result.scenario : line.split(" ").slice(1, 3).join(" ");
  const ok = Boolean(result && result.pass);
  failed = failed || !ok;
  console.log("PLAY " + (ok ? "PASS " : "FAIL ") + name + " " + (result ? (result.failures || []).join("; ") + " " + JSON.stringify(result.timing) : line.slice(-900)));
}
process.exit(failed ? 1 : 0);
' "$out/run/summary.txt"
