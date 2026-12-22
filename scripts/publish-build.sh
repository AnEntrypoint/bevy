#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
build=${1:?usage: publish-build.sh <build dir> <commit>}
sha=${2:?commit}
tag=planet-builds
repo=${GITHUB_REPOSITORY:-AnEntrypoint/bevy}
keep=${PUBLISHED_BUILDS_KEPT:-12}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
tar -czf "$work/planet-$sha.tar.gz" --exclude=./assets --exclude=./.complete -C "$build" .
gh release view "$tag" --repo "$repo" > /dev/null 2>&1 || gh release create "$tag" --repo "$repo" --prerelease --title "Planet viewer builds" --notes "Builds the per-commit browser check draws; the newest $keep and the accepted image baselines are kept." || true
gh release upload "$tag" "$work/planet-$sha.tar.gz" --repo "$repo" --clobber
gh release view "$tag" --repo "$repo" --json assets -q '.assets | sort_by(.createdAt) | reverse | .[].name' | tail -n +$((keep + 1)) | while read -r name; do
  accepted=${name#planet-}
  grep -q "${accepted%.tar.gz}" scripts/image-baseline.txt || gh release delete-asset "$tag" "$name" --repo "$repo" --yes
done
echo "PUBLISHED planet-$sha.tar.gz"
