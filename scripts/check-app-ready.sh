#!/usr/bin/env bash
set -u
rc=0
for dir in "$@"; do
  for f in "$dir"/run.txt "$dir"/batch-*.txt; do
    [ -f "$f" ] || continue
    if grep -qs "wasm boot failed\|PAGE ERROR\|panicked\|RuntimeError\|unreachable" "$f"; then
      echo "APP_READY_CHECK $dir: page error in $(basename "$f")"
      rc=1
    fi
  done
  ready=$(grep -ho "PHASE [^ ]* app-ready [0-9]*ms" "$dir"/batch-*.txt 2>/dev/null | head -1 | sed 's/.* \([0-9]*\)ms$/\1/')
  if [ -z "$ready" ]; then
    echo "APP_READY_CHECK $dir: no app-ready phase"
    rc=1
  elif [ "$ready" -gt 120000 ]; then
    echo "APP_READY_CHECK $dir: app-ready at $ready ms (limit 120000)"
    rc=1
  else
    echo "APP_READY_CHECK $dir: ok, app-ready $ready ms"
  fi
done
exit $rc
