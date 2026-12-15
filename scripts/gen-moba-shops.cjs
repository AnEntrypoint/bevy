const fs = require('fs');
const src = fs.readFileSync(process.argv[2], 'utf8');
const re = /\{ id = (\d+), code = "[^"]*", name = "([^"]*)", tag = (\d+), x = (\d+), y = (\d+),\s*items = \{([^}]*)\} \}/g;
const shops = [];
let m;
while ((m = re.exec(src)) !== null) {
  const items = m[6].split(',').map((s) => s.trim().replace(/"/g, '')).filter(Boolean);
  shops.push({ name: m[2], tag: Number(m[3]), x: Number(m[4]), y: Number(m[5]), items });
}
const body = shops.map((s) => '    Shop { name: "' + s.name + '", tag: ' + s.tag + ', x_milli: ' + s.x + ', y_milli: ' + s.y + ', items: &[' + s.items.map((i) => '"' + i + '"').join(', ') + '] },').join('\n');
const out = 'pub struct Shop {\n    pub name: &\'static str,\n    pub tag: u8,\n    pub x_milli: i32,\n    pub y_milli: i32,\n    pub items: &\'static [&\'static str],\n}\n\npub const SHOPS: &[Shop] = &[\n' + body + '\n];\n\npub fn reach_milli(tag: u8) -> Option<i32> {\n    match tag {\n        1 => Some(20312),\n        2 => Some(9766),\n        4 => Some(10937),\n        _ => None,\n    }\n}\n';
process.stdout.write(out);
console.error('SHOPS', shops.length, 'ITEMS', shops.reduce((n, s) => n + s.items.length, 0));
