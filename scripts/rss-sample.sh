#!/usr/bin/env bash
out="$1"
while true; do
  date +%s >> "$out"
  ps -eo rss,args | grep -i "[c]hrom" | awk '{ s += $1 } END { print "chromium_rss_kb", s+0 }' >> "$out"
  free -m | awk 'NR==2 { print "mem_used_mb", $3, "avail_mb", $7 }' >> "$out"
  sleep 5
done
