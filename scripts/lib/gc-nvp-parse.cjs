const fs = require("fs");
const rows = [];
for (const line of fs.readFileSync(process.argv[2], "utf8").split("\n")) {
  const at = line.indexOf("GC: {");
  if (at < 0) continue;
  try { const row = JSON.parse(line.slice(at + 4)); if (row.gc === "mc") rows.push(row); } catch (error) {}
}
const stat = (k) => { const v = rows.map((r) => r[k]).filter((x) => typeof x === "number"); return v.length ? { mean: +(v.reduce((a, b) => a + b, 0) / v.length).toFixed(2), max: +Math.max(...v).toFixed(2) } : null; };
console.log("NVP " + JSON.stringify({ majors: rows.length, pause: stat("pause"), externalEpilogue: stat("heap.external.epilogue"), embedderEpilogue: stat("heap.embedder_tracing_epilogue"), perMajor: rows.map((r) => [+r.pause.toFixed(1), +(r["heap.external.epilogue"] || 0).toFixed(1), r.reason.slice(0, 32)]) }));
