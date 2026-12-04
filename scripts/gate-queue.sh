#!/usr/bin/env bash
set -u
label=${1:-}
body=${2:-}
out=${3:-}
cd "$(dirname "$0")/.." || exit 2
refuse() { echo "QUEUE_REFUSED $1"; exit 3; }
[ -n "$label" ] || refuse 'no label'
[ -n "$body" ] || refuse 'no window script'
[ -n "$out" ] || refuse 'no output file'
[ -f "$body" ] || refuse "window script missing: $body"
case "$body" in
  *.sh) bash -n "$body" || refuse "syntax error in $body" ;;
  *.cjs|*.mjs|*.js) node --check "$body" >/dev/null 2>&1 || refuse "syntax error in $body" ;;
esac
if grep -q 'game-wasm-build.sh' "$body" || grep -q 'game-wasm-build.sh' "$(grep -o 'scripts/[a-z-]*\.sh' "$body" | head -1)" 2>/dev/null; then
  CARGO_TARGET_DIR=target/wasm-rts timeout 900 cargo check --manifest-path wasm-game/Cargo.toml --target wasm32-unknown-unknown > /tmp/queue-wasm-check.$$ 2>&1 || refuse "wasm entry does not compile: $(grep -m1 '^error' /tmp/queue-wasm-check.$$)"
fi
if grep -q 'bridge-fanout.sh' "$body" && ! grep -q 'BRIDGE_REBUILD=1' "$body"; then
  plan=$(RTS_OUT="${TMPDIR:-/tmp}/queue-plan-$$" BRIDGE_DRY=1 bash scripts/bridge-fanout.sh 2>&1 | tail -1)
  case "$plan" in PLAN_RESULT\ would_run) ;; *) refuse "bridge window would be refused at run time: $plan" ;; esac
fi
locks=/workspace/tmp/bevy/queue-locks
mkdir -p "$locks" || refuse "cannot create $locks"
lock="$locks/$label.pid"
if [ -f "$lock" ] && kill -0 "$(cat "$lock")" 2>/dev/null; then refuse "label $label is already queued or running (pid $(cat "$lock"))"; fi
if [ "${QUEUE_DRY:-0}" = 1 ]; then echo QUEUE_DRY_OK $label; exit 0; fi
mkdir -p "$(dirname "$out")" || refuse "cannot create $(dirname "$out")"
setsid nohup node /workspace/hyperagent/scripts/gate-ticket.cjs run "$label" -- bash "$body" > "$out" 2>&1 < /dev/null &
echo $! > "$lock"
sleep 4
echo QUEUED $label pid $(cat "$lock") alive $(kill -0 "$(cat "$lock")" 2>/dev/null && echo yes || echo no)
