#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
pairs=${GAME_PAIRS:-webgpu:webgl2 webgl2:webgpu:bota}
ends=$((SECONDS + ${HEARTBEAT_LIMIT_S:-1800}))
failed=0
for pair in $pairs; do
  left=$((ends - SECONDS))
  if [ "$left" -le 0 ]; then
    echo "GAME_WIRE_RC $pair 124 the time limit passed before this pair ran"
    failed=1
    continue
  fi
  IFS=: read -r host joiner pack <<< "$pair"
  echo "GAME_WIRE_PAIR host $host joiner $joiner game ${pack:-moba}"
  GAME_RENDERER=$host GAME_JOINER_RENDERER=$joiner GAME_PACK=${pack:-moba} timeout "$left" node scripts/check-game-wireweave.cjs
  rc=$?
  echo "GAME_WIRE_RC $pair $rc"
  [ "$rc" = 0 ] || failed=1
done
left=$((ends - SECONDS))
if [ "$left" -gt 0 ]; then timeout "$left" node scripts/check-planet-off.cjs; rc=$?; else rc=124; fi
echo "GAME_PLANET_OFF_RC $rc"
[ "$rc" = 0 ] || failed=1
exit $failed
