#!/usr/bin/env bash
set -euo pipefail
sha=${1:?usage: publish-preview.sh <commit> <tag> <file>...}
tag=${2:?tag}
shift 2
repo=${GITHUB_REPOSITORY:?}
next=$tag-next
gh release delete "$next" --repo "$repo" --yes > /dev/null 2>&1 || true
gh api -X DELETE "repos/$repo/git/refs/tags/$next" --silent > /dev/null 2>&1 || true
gh api "repos/$repo/git/refs" -f ref="refs/tags/$next" -f sha="$sha" --silent || { echo "PUBLISH REFUSED $sha cannot be tagged, most likely because a workflow file changed on the default branch; $tag is left as it was"; exit 3; }
gh release create "$next" "$@" --repo "$repo" --target "$sha" --draft --prerelease --title "Bevy game preview" --notes "Release game built from $sha; the game witness passed on this commit."
gh release delete "$tag" --repo "$repo" --yes --cleanup-tag > /dev/null 2>&1 || true
gh release edit "$next" --repo "$repo" --tag "$tag" --target "$sha" --draft=false
gh api -X DELETE "repos/$repo/git/refs/tags/$next" --silent
