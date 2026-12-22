#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
name=$1
message=$2
shift 2
[ "$#" -gt 0 ] || { echo "usage: ci-branch.sh <name> <message> <path>..."; exit 2; }
index=$(mktemp)
trap 'rm -f "$index"' EXIT
export GIT_INDEX_FILE=$index
git read-tree HEAD
git add -A -- "$@"
tree=$(git write-tree)
commit=$(git commit-tree "$tree" -p HEAD -m "$message")
git diff --stat HEAD "$commit"
git push -q -f --no-verify origin "$commit:refs/heads/ci/$name"
gh workflow run planet-wasm.yml --ref "ci/$name"
echo "CI-BRANCH ci/$name $commit"
