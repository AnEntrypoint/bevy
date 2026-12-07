# Host tick p99, ten-client fan-out

Measured through scripts/bridge-fanout.sh (headless Chromium, host and ten clients, 1280 ticks).

## Latest valid measurement

- Source: /workspace/tmp/bevy/next/fanout-s7b.gate.out (tree d0210a1, same wasm and oracle as the earlier s7 run).
- Result: FANOUT PASS, host tick mean 4.569 ms, max 39.495 ms against the 62.5 ms budget, upper bound on p99 28 ms, 473 to 492 bytes per client per second.
- The p99 figure is reported, not a budget: the script prints an upper bound from a 1 ms histogram.

## This session's three runs

- /workspace/tmp/bevy/next/p99-1.out: no measurement. The browser binary path in scripts/bridge-fanout.sh (/usr/lib/chromium/chromium.real) does not exist on this machine; the browser is /data/cache/bin/chromium. Host and clients unreadable.
- /workspace/tmp/bevy/next/p99-2.out: no measurement. Node threw on an empty browser websocket URL (the same missing browser).
- /workspace/tmp/bevy/next/p99-3.out: never written.

No p99 number was measured in this session. The browser path has to be fixed before the next run, and that is a browser item held until D6 is decided.
