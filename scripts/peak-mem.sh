#!/usr/bin/env bash
set -u
"$@" &
pid=$!
peak=0
while kill -0 "$pid" 2>/dev/null; do
  kb=$(ps -eo rss,args | awk '/[c]hrom|[l]ive-buy-witness|[n]ostr-relay/ { s += $1 } END { print s + 0 }')
  if [ "$kb" -gt "$peak" ]; then peak=$kb; fi
  sleep 1
done
wait "$pid"
rc=$?
echo "PEAK_MB $((peak / 1024)) rc=$rc"
exit $rc
