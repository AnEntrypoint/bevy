export class YamlError extends Error {}

const NUMBER = /^[-+]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][-+]?\d+)?$/, HEX = /^[-+]?0x[0-9a-fA-F]+$/, OCTAL = /^0o[0-7]+$/;
const ESCAPES = { 0: "\0", a: "\x07", b: "\b", t: "\t", n: "\n", v: "\v", f: "\f", r: "\r", e: "\x1b", " ": " ", '"': '"', "/": "/", "\\": "\\", N: "\x85", _: "\xa0", L: "\u2028", P: "\u2029" };

export function scalar(text) {
  if (text === "" || text === "~" || /^(null|Null|NULL)$/.test(text)) return null;
  if (/^(true|True|TRUE)$/.test(text)) return true;
  if (/^(false|False|FALSE)$/.test(text)) return false;
  if (NUMBER.test(text)) return Number(text);
  if (HEX.test(text)) return text[0] === "-" ? -Number(text.slice(1)) : Number(text.replace("+", ""));
  if (OCTAL.test(text)) return Number(text);
  if (/^[-+]?\.(inf|Inf|INF)$/.test(text)) return text[0] === "-" ? -Infinity : Infinity;
  if (/^\.(nan|NaN|NAN)$/.test(text)) return NaN;
  return text;
}

export function readYaml(text, path = "yaml") {
  const source = text.replace(/^\ufeff/, "").replace(/\r\n?/g, "\n"), rows = source.split("\n"), lines = new Map();
  const fail = (line, what) => { throw new YamlError(`${path}:${line}: ${what}`); };
  let row = 0, col = 0;

  const isBlank = (r) => /^\s*(#.*)?$/.test(rows[r]);
  const indentOf = (r) => { const m = rows[r].match(/^[ \t]*/)[0]; if (m.includes("\t")) fail(r + 1, "a tab before a line"); return m.length; };
  const nextRow = () => { while (row < rows.length && isBlank(row)) row++; if (row < rows.length && /^(---|\.\.\.)(\s|$)/.test(rows[row])) { if (row === firstRow && rows[row].startsWith("---") && /^---\s*(#.*)?$/.test(rows[row])) { row++; return nextRow(); } fail(row + 1, "a second document"); } return row < rows.length; };
  let firstRow = 0; while (firstRow < rows.length && isBlank(firstRow)) firstRow++;

  const skip = (flow) => {
    for (;;) {
      while (col < rows[row].length && (rows[row][col] === " " || rows[row][col] === "\t")) col++;
      if (col < rows[row].length && !(rows[row][col] === "#" && (col === 0 || /\s/.test(rows[row][col - 1])))) return;
      if (!flow) { col = rows[row].length; return; }
      if (++row >= rows.length) fail(rows.length, "a bracket that is not closed");
      col = 0;
    }
  };

  const quoted = () => {
    const from = row + 1, quote = rows[row][col++]; let out = "";
    for (;;) {
      if (col >= rows[row].length) {
        let breaks = 0;
        do { if (++row >= rows.length) fail(from, "a quote that is not closed"); breaks++; } while (rows[row].trim() === "" && row + 1 < rows.length);
        out = out.replace(/[ \t]+$/, "") + (breaks === 1 ? " " : "\n".repeat(breaks - 1)); col = rows[row].match(/^\s*/)[0].length;
        continue;
      }
      const c = rows[row][col++];
      if (c === quote) { if (quote === "'" && rows[row][col] === "'") { out += "'"; col++; continue; } return out; }
      if (c !== "\\" || quote === "'") { out += c; continue; }
      const e = rows[row][col++];
      if (e === undefined) { if (++row >= rows.length) fail(from, "a quote that is not closed"); col = rows[row].match(/^\s*/)[0].length; continue; }
      const many = { x: 2, u: 4, U: 8 }[e];
      if (many) { const hex = rows[row].slice(col, col + many); if (!new RegExp(`^[0-9a-fA-F]{${many}}$`).test(hex)) fail(row + 1, "a wrong escape"); out += String.fromCodePoint(parseInt(hex, 16)); col += many; }
      else if (Object.hasOwn(ESCAPES, e)) out += ESCAPES[e];
      else fail(row + 1, `the escape \\${e}`);
    }
  };

  const reserved = (c) => { if (c === "&" || c === "*") fail(row + 1, "an anchor or an alias"); if (c === "!") fail(row + 1, "a tag"); if (c === "%" || c === "@" || c === "`") fail(row + 1, `text that begins with ${c} needs quotes`); };
  const put = (map, key, value, line, at) => { if (Object.hasOwn(map, key)) fail(line, `${key} is said twice`); if (key === "__proto__") fail(line, "the key __proto__"); map[key] = value; lines.set([...at, key].join("\0"), line); };

  const flow = (at) => {
    skip(true);
    const c = rows[row][col], from = row + 1;
    if (c === "[") {
      col++; const out = [];
      for (;;) { skip(true); if (rows[row][col] === "]") { col++; return out; } out.push(flow([...at, out.length])); skip(true); if (rows[row][col] === ",") col++; else if (rows[row][col] !== "]") fail(from, "a list without its comma or its end"); }
    }
    if (c === "{") {
      col++; const out = {};
      for (;;) {
        skip(true); if (rows[row][col] === "}") { col++; return out; }
        const line = row + 1, key = /["']/.test(rows[row][col]) ? quoted() : plainFlow(true); skip(true);
        let value = null;
        if (rows[row][col] === ":") { col++; skip(true); if (!/[,}]/.test(rows[row][col])) value = flow([...at, key]); }
        put(out, String(key), value, line, at); skip(true);
        if (rows[row][col] === ",") col++; else if (rows[row][col] !== "}") fail(from, "a map without its comma or its end");
      }
    }
    if (c === '"' || c === "'") return quoted();
    return scalar(plainFlow(false));
  };
  const plainFlow = (key) => {
    reserved(rows[row][col]);
    const from = col, text = rows[row];
    while (col < text.length && !/[,[\]{}]/.test(text[col]) && !(text[col] === ":" && (col + 1 === text.length || /[\s,[\]{}]/.test(text[col + 1]))) && !(text[col] === "#" && /\s/.test(text[col - 1] ?? " "))) col++;
    const said = text.slice(from, col).trim();
    if (said === "") fail(row + 1, key ? "a key that is empty" : "a value that is empty");
    return said;
  };

  const endOfLine = () => { skip(false); if (col < rows[row].length) fail(row + 1, `more than one value: ${rows[row].slice(col).trim()}`); row++; col = 0; };

  const folded = (indent) => {
    const head = rows[row].slice(col).replace(/\s+#.*$/, "").trim(), from = row + 1, m = head.match(/^([|>])([+-]?)([1-9]?)([+-]?)$/);
    if (!m) fail(from, `the block text ${head}`);
    row++; col = 0;
    let deep = m[3] ? indent + Number(m[3]) : 0; const said = [];
    for (; row < rows.length; row++) {
      if (rows[row].trim() === "") { said.push(rows[row].slice(deep || rows[row].length)); continue; }
      const own = rows[row].match(/^ */)[0].length;
      if (!deep) deep = own;
      if (own < deep || deep <= indent) break;
      said.push(rows[row].slice(deep));
    }
    const chomp = m[2] || m[4]; let end = said.length; while (end && said[end - 1].trim() === "") end--;
    const body = said.slice(0, end); let out = "";
    if (m[1] === "|") out = body.join("\n");
    else body.forEach((line, i) => { const was = body[i - 1]; out += i === 0 ? line : line === "" ? "\n" : was === "" ? line : /^\s/.test(line) || /^\s/.test(was) ? "\n" + line : " " + line; });
    return out + (chomp === "-" || !body.length ? "" : chomp === "+" ? "\n".repeat(1 + said.length - end) : "\n");
  };

  const keyAt = () => {
    const text = rows[row], start = col;
    if (/["']/.test(text[col])) { const was = [row, col], said = quoted(); if (row === was[0]) { let c = col; while (text[c] === " ") c++; if (text[c] === ":" && (c + 1 === text.length || /\s/.test(text[c + 1]))) { col = c + 1; return said; } } [row, col] = was; return null; }
    if (/[[{]/.test(text[col])) return null;
    for (let c = col; c < text.length; c++) {
      if (text[c] === "#" && c > start && /\s/.test(text[c - 1])) return null;
      if (text[c] === ":" && (c + 1 === text.length || /\s/.test(text[c + 1]))) { reserved(text[start]); if (text[start] === "?" && /\s/.test(text[start + 1])) fail(row + 1, "a key of its own line"); col = c + 1; return text.slice(start, c).trim(); }
    }
    return null;
  };

  const value = (indent, at, inSeq) => {
    skip(false);
    if (col >= rows[row].length) {
      row++; col = 0;
      if (!nextRow()) return null;
      const deep = indentOf(row), list = /^\s*-(\s|$)/.test(rows[row]);
      if (deep > indent || (deep === indent && list && !inSeq)) return block(deep, at);
      return null;
    }
    const c = rows[row][col];
    if (c === "|" || c === ">") return folded(indent);
    if (c === "[" || c === "{") { const out = flow(at); endOfLine(); return out; }
    if (c === '"' || c === "'") { const out = quoted(); endOfLine(); return out; }
    reserved(c);
    let said = rows[row].slice(col).replace(/(^|\s)#.*$/, "").trim();
    if (/:(\s|$)/.test(said)) fail(row + 1, `a second colon needs quotes: ${said}`);
    row++; col = 0;
    let gap = 0, more = false;
    while (row < rows.length) {
      if (rows[row].trim() === "") { gap++; row++; continue; }
      if (isBlank(row) || indentOf(row) <= indent) break;
      const next = rows[row].replace(/\s#.*$/, "").trim(); if (/:(\s|$)/.test(next)) fail(row + 1, "a map under a value");
      said += gap ? "\n".repeat(gap) + next : " " + next; gap = 0; more = true; row++;
    }
    return more ? said : scalar(said);
  };

  const block = (indent, at) => {
    if (/^\s*-(\s|$)/.test(rows[row])) {
      const out = [];
      while (nextRow() && indentOf(row) === indent && /^\s*-(\s|$)/.test(rows[row])) {
        col = indent + 1; const here = [...at, out.length]; lines.set(here.join("\0"), row + 1);
        while (rows[row][col] === " ") col++;
        const from = col, was = row;
        if (col < rows[row].length && rows[row][col] !== "#" && keyAt() !== null) { rows[was] = " ".repeat(from) + rows[was].slice(from); row = was; col = 0; out.push(block(from, here)); }
        else { row = was; col = from; if (/^-(\s|$)/.test(rows[row].slice(from))) { rows[row] = " ".repeat(from) + rows[row].slice(from); col = 0; out.push(block(from, here)); } else out.push(value(indent, here, true)); }
      }
      if (row < rows.length && nextRow() && indentOf(row) > indent) fail(row + 1, "a line that is further in than its list");
      return out;
    }
    const out = {};
    while (nextRow()) {
      const deep = indentOf(row);
      if (deep < indent) break;
      if (deep > indent) fail(row + 1, "a line that is further in than those before it");
      if (/^\s*-(\s|$)/.test(rows[row])) fail(row + 1, "a list among the lines of a map");
      col = indent; const line = row + 1, key = keyAt();
      if (key === null) fail(line, `no "key: value": ${rows[row].trim().slice(0, 80)}`);
      const own = [...at, key]; put(out, key, null, line, at);
      out[key] = value(indent, own, false);
    }
    return out;
  };

  if (!nextRow()) return { value: null, lines };
  const deep = indentOf(row); col = deep;
  let out;
  if (/^\s*-(\s|$)/.test(rows[row])) out = block(deep, []);
  else { const was = row, key = keyAt(); row = was; if (key !== null) { col = 0; out = block(deep, []); } else { col = deep; out = value(-1, [], false); } }
  if (nextRow()) fail(row + 1, "a line outside of everything before it");
  return { value: out, lines, line: (...at) => lines.get(at.join("\0")) ?? 0 };
}
