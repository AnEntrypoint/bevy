#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
timeout "${HEARTBEAT_LIMIT_S:-1800}" node scripts/check-game-wireweave.cjs
rc=$?
echo GAME_WIRE_RC $rc
exit $rc
