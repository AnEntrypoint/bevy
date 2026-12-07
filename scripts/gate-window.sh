#!/bin/bash
label=$1
shift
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
