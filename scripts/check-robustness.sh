#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.."
build=${1:?usage: check-robustness.sh <build dir> [out]}
out=${2:-target/robustness}
pages=
for case in ${ROBUSTNESS_CASES:-resize notimestamps deviceloss}; do pages="$pages page@m:_case=$case"; done
PRESENT_FLOOR_BUILDS="m=$build" FAST_WASM_DIR="$build" PRESENT_FLOOR_PROBE=scripts/lib/robustness-probe.js PRESENT_FLOOR_PAGES="$pages" bash scripts/check-present-floor.sh HEAD "$out" > /dev/null 2>&1
jump_cells=${VIEW_JUMP_CELLS:-1000}
PRESENT_FLOOR_SHOT_DIR="$out" PRESENT_FLOOR_BUILDS="m=$build" FAST_WASM_DIR="$build" PRESENT_FLOOR_PROBE=scripts/lib/pop-probe.js PRESENT_FLOOR_PAGES="page@m:pose=cruise&still=1&_case=jumps" bash scripts/check-present-floor.sh HEAD "$out/jumps" > /dev/null 2>&1
node -e '
const lines = require("fs").readFileSync(process.argv[1], "utf8").split("\n").filter((line) => line.startsWith("PRESENT-FLOOR"));
for (const line of lines) {
  let seen = {};
  try { seen = JSON.parse(line.slice(line.indexOf("{"))); } catch {}
  const pass = seen.ready === true && !seen.panic && seen.blank === false && seen.worst[0] < Number(process.argv[2]);
  console.log(line.slice(0, line.indexOf("{")) + JSON.stringify({ scenario: "jumps", pass, worstCells: seen.worst?.[0], limit: Number(process.argv[2]), frames: seen.frames }));
}' "$out/jumps/summary.txt" "$jump_cells" >> "$out/summary.txt"
awk '/^PRESENT-FLOOR/ { verdict = ($0 ~ /"pass":true/) ? "PASS" : "FAIL"; if (verdict == "FAIL") failed = 1; count++; print "ROBUSTNESS", verdict, substr($0, 15, 700) } END { exit (failed || count == 0) ? 1 : 0 }' "$out/summary.txt"
