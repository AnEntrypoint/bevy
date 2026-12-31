const TOKEN = /\/\/[^\n]*|\/\*[\s\S]*?\*\/|[A-Za-z_]\w*|&&|\|\||<<=|>>=|[-+*/%&|^<>=!]=|->|<<|>>|[^\s]/g;
const ENDS = new Set([",", ";", "{", "}", ":", "=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=", ">>=", "->", "return", "if", "while"]);

export function unmixed(text) {
  if (!text.includes("||") || !text.includes("&&")) return text;
  const open = () => ({ parts: [{ from: -1, to: -1, both: false }], hasOr: false });
  const marks = [], stack = [open()];
  const close = () => {
    const frame = stack[stack.length - 1];
    if (frame.hasOr) for (const part of frame.parts) if (part.both) marks.push([part.from, "("], [part.to, ")"]);
    stack[stack.length - 1] = open();
  };
  for (const found of text.matchAll(TOKEN)) {
    const word = found[0], at = found.index, end = at + word.length;
    if (word.startsWith("//") || word.startsWith("/*")) continue;
    if (word === ")" || word === "]") {
      close();
      if (stack.length > 1) { stack.pop(); const above = stack[stack.length - 1]; above.parts[above.parts.length - 1].to = end; }
      continue;
    }
    if (ENDS.has(word)) { close(); continue; }
    const frame = stack[stack.length - 1], part = frame.parts[frame.parts.length - 1];
    if (word === "||") { frame.hasOr = true; frame.parts.push({ from: -1, to: -1, both: false }); continue; }
    if (part.from < 0) part.from = at;
    part.to = end;
    if (word === "&&") part.both = true;
    if (word === "(" || word === "[") stack.push(open());
  }
  while (stack.length > 1) { close(); stack.pop(); }
  close();
  let out = "", from = 0;
  for (const [at, mark] of marks.sort((a, b) => a[0] - b[0])) { out += text.slice(from, at) + mark; from = at; }
  return out + text.slice(from);
}
