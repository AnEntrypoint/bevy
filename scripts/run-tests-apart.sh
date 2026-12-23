#!/usr/bin/env bash
set -u
dir=${1:?usage: run-tests-apart.sh <dir with test binaries> <shard> <shards>}
shard=${2:?shard}
shards=${3:?shards}
root=$(cd "$(dirname "$0")/.." && pwd)
memory=${TEST_MEMORY:-6G}
seconds=${TEST_SECONDS:-900}
logs=$(mktemp -d)
failed=()
ran=0
at=0
while read -r binary package filters; do
  chmod +x "$dir/$binary"
  names=$(cd "$root/$package" && "$dir/$binary" --list --format terse ${filters:+$filters} | sed -n 's/: test$//p')
  ignored=$(cd "$root/$package" && "$dir/$binary" --list --format terse --ignored ${filters:+$filters} | sed -n 's/: test$//p')
  for name in $names; do
    grep -qxF "$name" <<< "$ignored" && continue
    at=$((at + 1))
    [ $((at % shards)) -eq "$shard" ] || continue
    began=$(date +%s)
    log="$logs/$at.log"
    (cd "$root/$package" && sudo systemd-run --quiet --scope -p "MemoryMax=$memory" -p MemorySwapMax=0 --uid="$(id -u)" --gid="$(id -g)" env "PATH=$PATH" "HOME=$HOME" "BEVY_TEST_ICD=${BEVY_TEST_ICD:-}" timeout -k 10 "$seconds" "$dir/$binary" --exact "$name" --nocapture) > "$log" 2>&1 < /dev/null
    code=$?
    ran=$((ran + 1))
    took=$(($(date +%s) - began))
    if [ "$code" -eq 0 ]; then
      echo "ok $name ${took}s"
      continue
    fi
    [ "$code" -eq 124 ] && [ "$took" -lt "$seconds" ] && code=137
    case "$code" in 124) why="ran over ${seconds}s" ;; 137) why="used over $memory or was killed" ;; *) why="exit $code" ;; esac
    echo "FAILED $name ($why, ${took}s)"
    grep -vE '^$' "$log" | tail -${TEST_LOG_LINES:-60} | cut -c1-1500 | sed 's/^/    /'
    failed+=("$name ($why)")
  done
done < "$dir/binaries.txt"
echo "RAN $ran tests, ${#failed[@]} failed"
printf 'FAILED-TEST %s\n' ${failed[@]+"${failed[@]}"} | grep -v '^FAILED-TEST $'
[ "${#failed[@]}" -eq 0 ] && [ "$ran" -gt 0 ]
