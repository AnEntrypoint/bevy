import { createHash } from 'node:crypto';
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const source = resolve(dirname(fileURLToPath(import.meta.url)), '..', 'web');
const [site] = process.argv.slice(2);
const { TURN_URLS: urls, TURN_USERNAME: username, TURN_CREDENTIAL: credential } = process.env;
const list = (urls ?? '').split(',').filter(Boolean);

const fail = (text) => {
  console.error(text);
  process.exit(1);
};

if (!site) fail('usage: TURN_URLS=turn:host:port TURN_USERNAME=... TURN_CREDENTIAL=... node scripts/set-turn.mjs <built site>');
if (!list.length || !list.every((url) => /^turns?:/.test(url)) || !username || !credential) fail('TURN_URLS (turn: or turns:, comma separated), TURN_USERNAME and TURN_CREDENTIAL are all needed');
if (resolve(site) === source || resolve(site).startsWith(source + sep)) fail('refusing to write a credential into the source tree; give the built copy that is published');

const files = readdirSync(site, { recursive: true }).filter((name) => /(^|[\\/])shell[\\/]turn-config\.mjs$/.test(name)).map((name) => join(site, name));
if (!files.length) fail('no shell/turn-config.mjs under ' + site);

const text = 'export const TURN_CONFIG = ' + JSON.stringify([{ urls: list, username, credential }]) + ';\n';
for (const file of files) writeFileSync(file, text);

for (const name of readdirSync(site, { recursive: true }).filter((each) => /(^|[\\/])manifest\.json$/.test(each))) {
  const at = join(site, name);
  const manifest = JSON.parse(readFileSync(at, 'utf8'));
  const changed = files.map((file) => relative(dirname(at), file).split(sep).join('/')).filter((each) => typeof manifest.files?.[each] === 'string');
  for (const each of changed) manifest.files[each] = createHash('sha256').update(text).digest('hex');
  if (changed.length) writeFileSync(at, JSON.stringify(manifest, null, 2) + '\n');
}

console.log('TURN server written into ' + files.length + ' file(s). Anyone who opens the published page can read its password.');
