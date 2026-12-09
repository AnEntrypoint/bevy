#!/bin/bash
set -u
fail=0
out=$(bash scripts/gate-window.sh T "A=node scripts/does-not-exist-xyz.cjs" 2>&1); rc=$?
if [ "$rc" -eq 2 ] && echo "$out" | grep -q "T_REFUSED missing script scripts/does-not-exist-xyz.cjs"; then echo "PASS refuses a missing script before anything runs"; else echo "FAIL refusal: rc=$rc $out"; fail=1; fi
out=$(bash scripts/gate-window.sh T "A=true" 2>&1); rc=$?
if [ "$rc" -eq 0 ] && echo "$out" | grep -q "T_DONE"; then echo "PASS a clean window completes and prints its completion line"; else echo "FAIL clean window: rc=$rc $out"; fail=1; fi
out=$(bash scripts/gate-window.sh T "A=false" 2>&1); rc=$?
if [ "$rc" -ne 0 ] && ! echo "$out" | grep -q "T_DONE"; then echo "PASS a failing step gives no completion line"; else echo "FAIL failing window: rc=$rc $out"; fail=1; fi
printf "#!/bin/bash\nif then\n" > scripts/.gate-window-broken.sh
out=$(bash scripts/gate-window.sh T "A=bash scripts/.gate-window-broken.sh" 2>&1); rc=$?
rm -f scripts/.gate-window-broken.sh
if [ "$rc" -eq 2 ] && echo "$out" | grep -q "T_REFUSED"; then echo "PASS refuses a script with a syntax error before anything runs"; else echo "FAIL syntax refusal: rc=$rc $out"; fail=1; fi
touch -d 2000-01-01 scripts/.gate-stale.wasm
out=$(bash scripts/gate-window.sh T "A=test -f scripts/.gate-stale.wasm" 2>&1); rc=$?
rm -f scripts/.gate-stale.wasm
if [ "$rc" -eq 2 ] && echo "$out" | grep -q "T_REFUSED stale wasm"; then echo "PASS refuses a wasm older than its sources"; else echo "FAIL stale wasm: rc=$rc $out"; fail=1; fi
touch scripts/.gate-fresh.wasm
out=$(bash scripts/gate-window.sh T "A=test -f scripts/.gate-fresh.wasm" 2>&1); rc=$?
rm -f scripts/.gate-fresh.wasm
if [ "$rc" -eq 0 ] && echo "$out" | grep -q "T_DONE"; then echo "PASS accepts a wasm newer than its sources"; else echo "FAIL fresh wasm: rc=$rc $out"; fail=1; fi
[ "$fail" -eq 0 ] && echo "GATE_WINDOW_CHECK_PASS 6" || echo "GATE_WINDOW_CHECK_FAIL"
exit $fail
