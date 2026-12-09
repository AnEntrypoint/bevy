#!/bin/bash
label=$1
shift
refuse() {
  echo "${label}_REFUSED $1"
  exit 2
}
for step in "$@"; do
  cmd=${step#*=}
  [ -n "$cmd" ] || refuse "empty command in ${step%%=*}"
  for token in $cmd; do
    case "$token" in
      scripts/*.cjs|scripts/*.mjs|scripts/*.js|scripts/*.sh|scripts/*.py)
        [ -f "$token" ] || refuse "missing script $token"
        case "$token" in
          *.sh) bash -n "$token" || refuse "syntax error in $token" ;;
          *) node --check "$token" || refuse "syntax error in $token" ;;
        esac ;;
      *.wasm)
        if [ -f "$token" ] && [ -n "$(find src wasm-game/src -newer "$token" -print -quit 2>/dev/null)" ]; then refuse "stale wasm $token: a source is newer"; fi ;;
    esac
  done
done
failed=0
for step in "$@"; do
  name=${step%%=*}
  cmd=${step#*=}
  bash -c "$cmd"
  rc=$?
  echo "${name}_RC $rc"
  if [ "$rc" -ne 0 ] && [ "$failed" -eq 0 ]; then failed=$rc; fi
done
if [ "$failed" -ne 0 ]; then
  echo "${label}_FAILED ${failed}"
  exit "$failed"
fi
echo "${label}_DONE"
