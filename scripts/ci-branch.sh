#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
name=$1
message=$2
shift 2
[ "$#" -gt 0 ] || { echo "usage: ci-branch.sh <branch: compile/... only checks that every crate compiles, packs/... carries the recordings over to changed packs, wasm/... builds the viewer, match/... plays the whole bot matches, ci/... also runs the tests> <message> <path>..."; exit 2; }
index=$(mktemp)
trap 'rm -f "$index"' EXIT
export GIT_INDEX_FILE=$index
git read-tree HEAD
git add -A -- "$@"
tree=$(git write-tree)
commit=$(git commit-tree "$tree" -p HEAD -m "$message")
git diff --shortstat HEAD "$commit"
tries=0
until timeout 240 git -c http.postBuffer=157286400 -c http.version=HTTP/1.1 push -q -f --no-verify origin "$commit:refs/heads/$name"; do
  tries=$((tries + 1))
  [ "$tries" -lt 6 ] || { echo "CI-BRANCH FAIL $name was not pushed"; exit 1; }
  sleep 5
done
case "$name" in compile/*|packs/*|match/*|slim/*) ;; *) gh workflow run planet-wasm.yml --ref "$name" ;; esac
echo "CI-BRANCH $name $commit"
