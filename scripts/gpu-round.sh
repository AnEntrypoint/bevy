#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
out=/workspace/tmp/bevy/next/gpu-round
mkdir -p "$out"
: > "$out/summary.txt"
start=$(date +%s)
free -m | sed -n 2p | sed 's/^/MEM_START /' >> "$out/summary.txt"
export DISPLAY=:1.0 XAUTHORITY=/data/cache/srt-desktop/instances/desk1/xauth
RELAY_PORT=9988 timeout 480 bash scripts/peak-mem.sh node scripts/real-hidden-tab.cjs > "$out/hidden.txt" 2>&1
echo "HIDDEN_RC $? $(grep -o 'REAL_HIDDEN .*' "$out/hidden.txt" | cut -c1-200)" >> "$out/summary.txt"
pkill -f /usr/lib/chromium/chromium 2>/dev/null
pkill -f /usr/lib/chromium/chromium 2>/dev/null
sleep 2
nv_poses=${FAST_POSES_NVIDIA:-flight,orbit,high}
am_poses=${FAST_POSES_AMD:-flight,orbit}
export FLIGHT_SECONDS=${FLIGHT_SECONDS:-60}
FAST_POSES_NVIDIA="$nv_poses" FAST_POSES_AMD="$am_poses" FAST_OUT="$out" timeout 1100 bash scripts/peak-mem.sh bash scripts/planet-capture-fast.sh round > "$out/fast-peak.txt" 2>&1
echo "FAST_RC $? $(tail -1 "$out/fast-peak.txt")" >> "$out/summary.txt"
pkill -f /usr/lib/chromium/chromium 2>/dev/null
sleep 2
node scripts/hitch-ceiling.cjs "$out"/batch-round-nvidia.txt "$out"/batch-round-amd.txt > "$out/hitch.json" 2>"$out/hitch.err"
echo "HITCH_RC $?" >> "$out/summary.txt"
free -m | sed -n 2p | sed 's/^/MEM_END /' >> "$out/summary.txt"
echo "ROUND_SECONDS $(( $(date +%s) - start ))" >> "$out/summary.txt"
node scripts/gpu-round-verdict.cjs "$out" "$nv_poses" "$am_poses" > "$out/verdict.json" 2>&1
verdict=$?
echo "VERDICT_RC $verdict" >> "$out/summary.txt"
echo ROUND_DONE >> "$out/summary.txt"
exit $verdict
