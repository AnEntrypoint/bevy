import { resolve } from "node:path";
import { gapsOf, prepare, readArguments, ROOT } from "./convert.mjs";
import * as contract from "../../web/spawn/core/contract.mjs";
import { provided } from "./site.mjs";

const said = readArguments([...process.argv.slice(2), "-"].slice(0, process.argv.length - 1)), names = provided(ROOT), lacks = [];
for (const [name, file] of Object.entries({ ...contract.names, ...contract.rewriteFrom })) { const all = names(file); if (!all?.has(name)) lacks.push(`web/spawn/${file}: ${all ? "does not export" : "is not there for"} ${name}`); }
const { gaps } = await prepare(resolve(said._[0]), said, (line) => console.error(line));
for (const g of gaps) if (!g.path.startsWith("web/spawn/")) lacks.push(`${g.path}:${g.line}: ${g.what}`);
for (const line of lacks) console.log(line);
console.log(lacks.length ? `${lacks.length} names without a provider or a place` : "every name has its provider");
process.exitCode = lacks.length ? 2 : 0;
export { gapsOf };
