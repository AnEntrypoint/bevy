#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
PW=${PW:-/data/workspace/tools/gm/.gmnew/pw/bin/playwriter-project}
export PLAYWRITER_IDLE_MS=${PLAYWRITER_IDLE_MS:-900000} PLAYWRITER_BROWSER_PATH=/data/cache/bin/chromium
export PLAYWRITER_CHROMIUM_ARGS='["--force-webrtc-ip-handling-policy=default_public_and_private_interfaces","--allow-loopback-in-peer-connection","--disable-features=WebRtcHideLocalIpsWithMdns","--no-proxy-server"]'
$PW stop > /dev/null 2>&1
$PW start > "${RTS_OUT:-/tmp}/avian-pw-start.log" 2>&1 || { echo AVIAN_WIRE_REFUSED playwriter start; exit 3; }
port=$($PW status --json 2>/dev/null | sed -n '/^{/,$p' | node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>console.log(JSON.parse(s).debugPort))')
( while sleep 20; do $PW status > /dev/null 2>&1; done ) &
hb=$!
echo ENV $(env | grep -i -E 'PLAYWRITER|proxy|SANDBOX' | sed 's/=.*/=<set>/' | tr '\n' ' ')
ps -eo args | grep -m1 'remote-debugging-port' | tr ' ' '\n' | grep -E '^--(no-sandbox|force-webrtc|allow-loopback|disable-features|no-proxy)' | tr '\n' ' '; echo
CDP_URL=http://127.0.0.1:$port node scripts/check-avian-wireweave.cjs
rc=$?
kill $hb 2>/dev/null
echo AVIAN_WIRE_RC $rc
exit $rc
