#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
build=${1:?usage: publish-build.sh <build dir> <commit> [planet|game|game-release]}
sha=${2:?commit}
kind=${3:-planet}
case "$kind" in planet) wasm=bevy-jayzee-wasm_bg.wasm; keep=12 ;; game) wasm=bevy-game-wasm_bg.wasm; keep=4 ;; game-release) wasm=bevy-game-wasm_bg.wasm; keep=2 ;; *) echo "PUBLISH FAIL no build kind $kind"; exit 2 ;; esac
[ -s "$build/$wasm" ] && [ -s "$build/index.html" ] || { echo "PUBLISH FAIL $build holds no $kind build"; exit 1; }
tag=${kind%-release}-builds
repo=${GITHUB_REPOSITORY:-AnEntrypoint/bevy}
keep=${PUBLISHED_BUILDS_KEPT:-$keep}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
left_out=()
[ "$kind" != planet ] || left_out=(--exclude=./assets)
tar -czhf "$work/$kind-$sha.tar.gz" "${left_out[@]}" --exclude=./.complete -C "$build" .
gh release view "$tag" --repo "$repo" > /dev/null 2>&1 || gh release create "$tag" --repo "$repo" --prerelease --title "Builds of the $kind page" --notes "What the Kaggle checks draw; the newest $keep are kept, and the accepted image baselines." || true
gh release upload "$tag" "$work/$kind-$sha.tar.gz" --repo "$repo" --clobber
gh release view "$tag" --repo "$repo" --json assets -q '.assets | sort_by(.createdAt) | reverse | .[].name' | grep -E "^$kind-[0-9a-f]{40}\.tar\.gz$" | tail -n +$((keep + 1)) | while read -r name; do
  accepted=${name#"$kind"-}
  grep -q "${accepted%.tar.gz}" scripts/image-baseline.txt || gh release delete-asset "$tag" "$name" --repo "$repo" --yes
done
echo "PUBLISHED $kind-$sha.tar.gz"
