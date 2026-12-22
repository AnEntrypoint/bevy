#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
name=$1
message=$2
shift 2
[ "$#" -gt 0 ] || { echo "usage: ci-branch.sh <branch: compile/... only checks that every crate compiles, wasm/... builds the viewer, ci/... also runs the tests> <message> <path>..."; exit 2; }
index=$(mktemp)
trap 'rm -f "$index"' EXIT
export GIT_INDEX_FILE=$index
git read-tree HEAD
git add -A -- "$@"
tree=$(git write-tree)
commit=$(git commit-tree "$tree" -p HEAD -m "$message")
git diff --shortstat HEAD "$commit"
git push -q -f --no-verify origin "$commit:refs/heads/$name"
case "$name" in compile/*) ;; *) gh workflow run planet-wasm.yml --ref "$name" ;; esac
echo "CI-BRANCH $name $commit"
