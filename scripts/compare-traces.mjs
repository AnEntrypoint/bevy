import fs from "node:fs";
const pairs = process.argv.slice(2);
const load = (p) => fs.readFileSync(p, "utf8").split("\n").filter(Boolean).map((line) => line.split("\t"));
let status = 0;
for (let i = 0; i + 1 < pairs.length; i += 2) {
  const bevy = load(pairs[i]);
  const sim = load(pairs[i + 1]);
  const head = pairs[i] + " vs " + pairs[i + 1];
  if (bevy.length !== sim.length) {
    console.log(head + ": entries " + bevy.length + " vs " + sim.length);
    status = 1;
    continue;
  }
  let valueDiffs = 0;
  let first = null;
  const aliases = new Map();
  for (let k = 0; k < bevy.length; k++) {
    if (bevy[k][1] !== sim[k][1]) {
      valueDiffs++;
      if (first === null) first = k;
    }
    if (bevy[k][0] !== sim[k][0]) {
      const key = bevy[k][0] + " = " + sim[k][0];
      aliases.set(key, (aliases.get(key) ?? 0) + 1);
    }
  }
  console.log(head + ": entries " + bevy.length + ", value differences " + valueDiffs + ", label aliases " + aliases.size);
  if (valueDiffs) {
    status = 1;
    console.log("  first value difference at entry " + first + ": bevy " + bevy[first][0] + " " + bevy[first][1].slice(0, 48) + " sim " + sim[first][0] + " " + sim[first][1].slice(0, 48));
  }
  for (const [name, n] of aliases) console.log("  alias " + name + " x" + n);
}
process.exit(status);
