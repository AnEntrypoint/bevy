#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
f=web/vendor/wireweave/src/data.js
out=${PEER_OUT:-/workspace/tmp/bevy/next/relay-peer-open}
mkdir -p "$out"
fix=$(git rev-parse f677784)
trap 'git checkout -q -- "$f"' EXIT
run() {
  local tag=$1 port=$2
  RELAY_PORT=$port timeout 300 node scripts/relay-peer-open-witness.cjs > "$out/$tag.txt" 2>&1
  echo "$tag exit=$? $(tail -1 "$out/$tag.txt")" >> "$out/summary.txt"
}
: > "$out/summary.txt"
git show "$fix^:$f" > "$f"
run control-no-deadline 9991
git checkout -q -- "$f"
run deadline 9993
run deadline-again 9995
echo DONE >> "$out/summary.txt"
