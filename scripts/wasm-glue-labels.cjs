const fs = require('fs');

const [glue] = process.argv.slice(2);
const source = fs.readFileSync(glue, 'utf8');
const setter = /arg0\.label = getStringFromWasm0\(arg1, arg2\);/g;
const count = (source.match(setter) || []).length;
if (count === 0) throw new Error('no label setters in ' + glue + ': the wasm-bindgen glue changed shape');
fs.writeFileSync(glue, source.replace(setter, 'if (globalThis.__keepGpuLabels) arg0.label = getStringFromWasm0(arg1, arg2);'));
console.log(JSON.stringify({ kind: 'wasm-glue-labels', setters: count }));
