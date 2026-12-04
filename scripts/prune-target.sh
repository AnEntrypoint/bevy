#!/bin/bash
set -u
root="${PRUNE_ROOT:-$(cd "$(dirname "$0")/.." && pwd)}"
target="$root/target"
days="${PRUNE_DAYS:-2}"
dry="${PRUNE_DRY:-0}"
profiles="debug release wasm-rts wasm-viewer witness wasm32-unknown-unknown"
now=$(date +%s)
limit=$((days * 86400))
for p in $profiles; do
  dir="$target/$p"
  [ -d "$dir" ] || continue
  newest=$(find "$dir" -type f -printf '%T@\n' 2>/dev/null | sort -n | tail -1)
  newest=${newest%.*}
  [ -n "$newest" ] || newest=0
  age=$((now - newest))
  if [ "$age" -lt "$limit" ]; then echo KEEP_RECENT $p age_h $((age / 3600)); continue; fi
  if pgrep -f -- "$dir" > /dev/null 2>&1; then echo KEEP_IN_USE $p process; continue; fi
  lock="$dir/.cargo-lock"
  if [ -f "$lock" ] && ! flock -n "$lock" true; then echo KEEP_LOCKED $p; continue; fi
  if [ "$dry" = 1 ]; then echo WOULD_PRUNE $p age_h $((age / 3600)); continue; fi
  rm -rf -- "$dir" && echo PRUNED $p age_h $((age / 3600))
done
