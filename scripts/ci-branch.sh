#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
name=$1
message=$2
shift 2
[ "$#" -gt 0 ] || { echo "usage: ci-branch.sh <branch, ci/... also runs the tests> <message> <path>..."; exit 2; }
index=$(mktemp)
trap 'rm -f "$index"' EXIT
export GIT_INDEX_FILE=$index
git read-tree HEAD
git add -A -- "$@"
tree=$(git write-tree)
commit=$(git commit-tree "$tree" -p HEAD -m "$message")
git diff --stat HEAD "$commit"
git push -q -f --no-verify origin "$commit:refs/heads/$name"
gh workflow run planet-wasm.yml --ref "$name"
echo "CI-BRANCH $name $commit"
