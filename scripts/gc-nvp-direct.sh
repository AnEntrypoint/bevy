#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
build=${1:?usage: gc-nvp-direct.sh <build> <out> <query> [seconds] [icd]}
out=${2:?out}
query=${3:-clearonly=1}
seconds=${4:-60}
icd=${5:-/usr/share/vulkan/icd.d/nvidia_icd.json}
mkdir -p "$out"
root=$(mktemp -d)
profile=$(mktemp -d)
mkdir -p "$root/web"
ln -s "$build" "$root/web/w"
cp web/present-floor.html "$root/web/present-floor.html"
[ -d "$build/assets" ] || cp -r assets "$build/assets"
if [ -n "${GC_NVP_COUNTERS:-}" ]; then
  GC_NVP_START_BLANK=1
  GC_NVP_ATTACH="$out/counters-attach.json"
  node -e 'const fs = require("fs"); fs.writeFileSync(process.argv[2], JSON.stringify([["Page.enable", {}], ["Page.addScriptToEvaluateOnNewDocument", { source: fs.readFileSync(process.argv[1], "utf8") }], ["Page.navigate", { url: "__URL__" }]]));' scripts/lib/gc-counters.js "$GC_NVP_ATTACH"
fi
port=${GC_NVP_PORT:-9620}
debug=${GC_NVP_DEBUG:-9621}
SERVE_ROOT="$root" PORT="$port" python3 scripts/serve-wasm.py > "$out/serve.log" 2>&1 &
srv=$!
trap 'kill $srv 2>/dev/null; [ -n "${browser:-}" ] && kill $browser 2>/dev/null; rm -rf "$root" "$profile"' EXIT
for _ in $(seq 60); do [ "$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$port/web/w/index.html")" = 200 ] && break; sleep 1; done
case "$query" in floor:*) url="http://127.0.0.1:$port/web/present-floor.html?${query#floor:}" ;; *) url="http://127.0.0.1:$port/web/w/index.html?$query" ;; esac
offload=()
case "$icd" in *nvidia*) offload=(__NV_PRIME_RENDER_OFFLOAD=1 __GLX_VENDOR_LIBRARY_NAME=nvidia) ;; esac
env VK_ICD_FILENAMES="$icd" "${offload[@]}" DISPLAY=:1.0 XAUTHORITY=/data/cache/srt-desktop/instances/desk1/xauth /data/cache/bin/chromium --user-data-dir="$profile" --remote-debugging-port="$debug" --no-first-run --no-default-browser-check --disable-extensions --enable-unsafe-webgpu --enable-features=Vulkan --use-vulkan --enable-webgpu-developer-features --js-flags="--trace-gc-nvp ${GC_NVP_JS_FLAGS:-}" --enable-logging=stderr --v=0 "${GC_NVP_START_BLANK:+about:blank}${GC_NVP_START_BLANK:-$url}" > "$out/chrome.log" 2>&1 &
browser=$!
attach_pid=
if [ -n "${GC_NVP_ATTACH:-}" ]; then
  for _ in $(seq 30); do curl -s "http://127.0.0.1:$debug/json" | grep -q webSocketDebuggerUrl && break; sleep 1; done
  node -e '
const [port, methods, hold, url] = process.argv.slice(1);
(async () => {
  const pages = await (await fetch("http://127.0.0.1:" + port + "/json")).json();
  const page = pages.find((p) => p.type === "page");
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((r) => ws.addEventListener("open", r));
  let id = 0;
  const events = [];
  let complete = null;
  const done = new Promise((resolve) => { complete = resolve; });
  ws.addEventListener("message", (message) => {
    const data = JSON.parse(message.data);
    if (data.method === "Tracing.dataCollected") events.push(...data.params.value);
    if (data.method === "Tracing.tracingComplete") complete();
  });
  const commands = JSON.parse(require("fs").readFileSync(methods, "utf8").split("__URL__").join(url));
  for (const [method, params] of commands) ws.send(JSON.stringify({ id: ++id, method, params: params || {} }));
  setTimeout(async () => {
    if (JSON.stringify(commands).includes("Tracing.start")) {
      ws.send(JSON.stringify({ id: ++id, method: "Tracing.end" }));
      await Promise.race([done, new Promise((r) => setTimeout(r, 15000))]);
      const names = new Map();
      for (const e of events) if (e.ph === "M" && e.name === "thread_name") names.set(e.pid + ":" + e.tid, e.args.name);
      const main = events.filter((e) => names.get(e.pid + ":" + e.tid) === "CrRendererMain" && e.ph === "X");
      const durations = (name) => main.filter((e) => e.name === name).map((e) => +(e.dur / 1000).toFixed(1));
      console.log("TRACE " + JSON.stringify({ events: events.length, epilogue: durations("V8.GC_HEAP_EXTERNAL_EPILOGUE").filter((d) => d > 0.5), major: durations("MajorGC") }));
    }
    process.exit(0);
  }, Number(hold) * 1000);
})();
' "$debug" "$GC_NVP_ATTACH" "$seconds" "$url" > "$out/attach.log" 2>&1 &
  attach_pid=$!
fi
sleep "$seconds"
[ -n "$attach_pid" ] && { for _ in $(seq 20); do kill -0 $attach_pid 2>/dev/null || break; sleep 1; done; kill $attach_pid 2>/dev/null; cat "$out/attach.log"; }
node -e '
const port = process.argv[1];
(async () => {
  const pages = await (await fetch("http://127.0.0.1:" + port + "/json")).json();
  const page = pages.find((p) => p.type === "page");
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((r) => ws.addEventListener("open", r));
  ws.send(JSON.stringify({ id: 1, method: "Runtime.evaluate", params: { expression: "JSON.stringify({ mem: window.__memStats ? { msgsIn: window.__memStats.msgsIn, bytesIn: window.__memStats.bytesIn, msgsOut: window.__memStats.msgsOut, bytesOut: window.__memStats.bytesOut, calls: window.__memStats.calls, samples: window.__memStats.samples } : null, ready: document.getElementById(\"app-status\")?.dataset.appReady ?? null, floor: window.__floorReady ?? null, panic: window.__bevyPanic ?? null, gaps: window.__gapProbe ? (() => { const g = window.__gapProbe.filter((x) => x[0] > 15000).map((x) => x[1]); const s = [...g].sort((a, b) => b - a); const k = Math.min(40, s.length); return { count: g.length, over8: g.filter((x) => x > 8).length, over12: g.filter((x) => x > 12).length, over16: g.filter((x) => x > 16).length, top40Mean: k ? +(s.slice(0, k).reduce((a, b) => a + b, 0) / k).toFixed(2) : null, top: s.slice(0, 8) }; })() : null })", returnByValue: true } }));
  ws.addEventListener("message", (m) => { const d = JSON.parse(m.data); if (d.id === 1) { console.log("STATE " + d.result.result.value); process.exit(0); } });
  setTimeout(() => { console.log("STATE timeout"); process.exit(0); }, 5000);
})();
' "$debug" > "$out/state.txt" 2>&1
kill $browser 2>/dev/null
sleep 2
node scripts/lib/gc-nvp-parse.cjs "$out/chrome.log" > "$out/nvp.txt"
cat "$out/state.txt" "$out/nvp.txt"
