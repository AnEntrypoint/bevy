#!/usr/bin/env bash
set -euo pipefail
usage="usage: slim-fetch.sh <game build such as game-<commit>, or run:<run id>:<artifact>> <old build dir> <new dir> [file to leave out]..."
what=${1:?$usage}
old=$(realpath "${2:?$usage}")
new=${3:?$usage}
shift 3
cd "$(dirname "$0")/.."
[ ! -e "$new" ] || { echo "SLIM FAIL $new exists"; exit 1; }
lock=${SLIM_LOCK:-target/slim-fetch.lock}
mkdir -p target "$(dirname "$new")"
exec 9> "$lock"
flock 9
work=$(mktemp -d -p target)
trap 'rm -rf "$work" scripts/slim-request.json' EXIT
node scripts/slim-build.mjs list "$old" "$work/have.json"
run=
build=$what
case "$what" in run:*) IFS=: read -r _ run build <<< "$what" ;; esac
jq -n --arg build "$build" --arg run "$run" --slurpfile have "$work/have.json" '{build: $build, run: $run, have: $have[0], without: $ARGS.positional}' --args "$@" > scripts/slim-request.json
branch=slim/$build
[ -z "$run" ] || branch=slim/$build-$run
pushed=$(GIT_LFS_SKIP_PUSH=1 bash scripts/ci-branch.sh "$branch" "changed files of $build" scripts/slim-request.json scripts/slim-build.mjs .github/workflows/slim-build.yml | tail -1)
commit=${pushed##* }
[[ "$commit" =~ ^[0-9a-f]{40}$ ]] || { echo "SLIM FAIL push: $pushed"; exit 1; }
url=https://github.com/AnEntrypoint/bevy/releases/download/slim-builds/slim-$commit.tar.zst
part=$work/slim.tar.zst
for try in $(seq 40); do
  sleep 20
  if curl -fsSL --connect-timeout 30 --limit-rate 40k --speed-limit 500 --speed-time 120 -C - -o "$part" "$url"; then
    mkdir -p "$new"
    zstd -dc --long=27 "$part" | tar -x -C "$new"
    node scripts/slim-build.mjs join "$new" "$old"
    echo "SLIM GOT $(stat -c %s "$part") bytes for $new"
    exit 0
  fi
done
echo "SLIM FAIL nothing at $url"
exit 1
