#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
branch=$1
dir=$2
sha=$(git ls-remote origin "refs/heads/$branch" | cut -f1)
[ -n "$sha" ] || { echo "FETCH-CI FAIL no branch $branch"; exit 1; }
id=$(gh run list --workflow planet-wasm.yml --branch "$branch" --limit 20 --json databaseId,headSha -q "[.[] | select(.headSha==\"$sha\")][0].databaseId")
[ -n "$id" ] || { echo "FETCH-CI FAIL no planet-wasm run for $branch at $sha"; exit 1; }
gh run watch "$id" --interval 20 > /dev/null 2>&1 || true
failed=$(gh run view "$id" --json jobs -q '[.jobs[].steps[] | select(.conclusion=="failure") | .name] | join(", ")')
[ -z "$failed" ] || echo "FETCH-CI run $id failed at: $failed"
rm -rf "$dir" && mkdir -p "$dir"
gh run download "$id" -n planet-wasm -D "$dir" &
wasm=$!
names=$(mktemp -d)
gh run download "$id" -n planet-wasm-names -D "$names"
wait "$wasm"
mv "$names"/*.names "$dir/" && rmdir "$names"
[ -s "$dir/bevy-jayzee-wasm_bg.wasm" ] || { echo "FETCH-CI FAIL run $id gave no build"; exit 1; }
echo "$sha" > "$dir/built" && touch "$dir/.complete"
echo "FETCH-CI $branch $sha run $id in $dir"
