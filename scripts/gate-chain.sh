#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
name=$1; pin=$2; queue_out=$3; shift 3
log=/workspace/tmp/bevy/next/sun-chain/$name.log
retry() { for i in $(seq 1 60); do "$@" && return 0; sleep 15; done; return 1; }
wait_green() {
  local sha=$1 id="" state="" conclusion=""
  for i in $(seq 1 240); do
    id=$(gh run list --workflow planet-wasm.yml --branch main --limit 300 --json databaseId,headSha -q ".[] | select(.headSha==\"$sha\") | .databaseId" 2>/dev/null | head -1)
    [ -n "$id" ] && break
    sleep 10
  done
  [ -n "$id" ] || { echo "no CI run for $sha" >> "$log"; return 1; }
  for i in $(seq 1 360); do
    read -r state conclusion < <(gh run view "$id" --json status,conclusion -q '.status + " " + (.conclusion // "")' 2>/dev/null)
    [ "$state" = completed ] && break
    sleep 20
  done
  echo "CI $sha run=$id status=$state conclusion=$conclusion" >> "$log"
  [ "$conclusion" = success ]
}
resolved=()
for sha in "$@"; do
  full=$(git rev-parse --verify --quiet "$sha^{commit}") || { echo "chain $name stopped: $sha does not resolve to a commit" >> "$log"; exit 1; }
  resolved+=("$full")
done
for sha in "${resolved[@]}"; do wait_green "$sha" || { echo "chain $name stopped: CI not green for $sha" >> "$log"; exit 1; }; done
GATE_EXCLUSIVE=1 bash scripts/gate-queue.sh "$name" "$pin" "$queue_out" >> "$log" 2>&1
