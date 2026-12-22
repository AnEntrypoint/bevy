#!/usr/bin/env node
import fs from "node:fs";

const [leftPath, rightPath] = process.argv.slice(2);
if (!leftPath || !rightPath) {
  console.error("usage: diff-start-trace.mjs <left.tsv> <right.tsv>");
  process.exit(2);
}

const rowsOf = (path) =>
  fs.readFileSync(path, "utf8")
    .split("\n")
    .filter((line) => line.length > 0)
    .map((line) => {
      const [label, hex] = line.split("\t");
      return { label, hex };
    });

const left = rowsOf(leftPath);
const right = rowsOf(rightPath);
const diffs = [];
for (let index = 0; index < Math.max(left.length, right.length); index += 1) {
  const l = left[index];
  const r = right[index];
  if (!l || !r || l.label !== r.label || l.hex !== r.hex) diffs.push({ index, left: l ?? null, right: r ?? null });
}

const byLabel = new Map();
for (const d of diffs) {
  const label = (d.left ?? d.right).label;
  byLabel.set(label, (byLabel.get(label) ?? 0) + 1);
}

console.log(`rows ${left.length} vs ${right.length}; differing rows ${diffs.length}`);
for (const [label, count] of byLabel) console.log(`label ${label}\t${count}`);
for (const d of diffs.slice(0, 20)) {
  console.log(`row ${d.index}: left ${d.left?.label ?? "-"} ${d.left?.hex ?? "-"} | right ${d.right?.label ?? "-"} ${d.right?.hex ?? "-"}`);
}
process.exit(diffs.length === 0 ? 0 : 1);
