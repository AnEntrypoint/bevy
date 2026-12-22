#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
cache_root=${WASM_CACHE:-/workspace/tmp/bevy/next/planet-wasm-cache}
wasm_inputs="src crates/planet crates/world assets wasm-viewer Cargo.toml Cargo.lock vendor scripts/build-wasm.sh scripts/wasm-strip.cjs scripts/wasm-glue-labels.cjs scripts/pack-planet-assets.cjs web/wasm-index.html web/wasm-boot.js web/planet-host.mjs web/pump-worker.js web/favicon.svg web/inspector.js web/status.json"
status=0
for ref in "$@"; do
  sha=$(git rev-parse "$ref^{commit}") || { echo "PREFETCH FAIL $ref is not a commit"; status=1; continue; }
  cached=$(for d in "$cache_root"/*/; do [ -f "$d/.complete" ] && [ -f "$d/built" ] || continue; b=$(cat "$d/built"); if git cat-file -e "$b^{commit}" 2>/dev/null && git diff --quiet "$b" "$sha" -- $wasm_inputs; then echo "${d%/}"; break; fi; done)
  if [ -n "$cached" ]; then echo "PREFETCH CACHED $ref $cached"; continue; fi
  found=$(gh run list --workflow planet-wasm.yml --limit 300 --json databaseId,headSha,conclusion -q '.[] | select(.conclusion=="success") | [.databaseId, .headSha] | @tsv' | while IFS=$'\t' read -r id built; do
    if git cat-file -e "$built^{commit}" 2>/dev/null && git diff --quiet "$built" "$sha" -- $wasm_inputs; then echo "$id $built"; break; fi
  done)
  [ -n "$found" ] || { echo "PREFETCH NONE $ref has no successful planet-wasm run with its inputs"; status=1; continue; }
  dir="$cache_root/${found%% *}"
  started=$(date +%s)
  rm -rf "$dir" && mkdir -p "$dir"
  if gh run download "${found%% *}" -n planet-wasm -D "$dir" > /dev/null 2>&1; then
    echo "${found##* }" > "$dir/built" && touch "$dir/.complete"
    echo "PREFETCH DOWNLOADED $ref $dir $(( $(date +%s) - started )) s"
  else
    echo "PREFETCH FAIL download of run ${found%% *} for $ref"; status=1
  fi
done
exit $status
