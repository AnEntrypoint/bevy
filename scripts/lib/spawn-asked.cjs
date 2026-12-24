'use strict';

const fs = require('node:fs');
const path = require('node:path');
const { askedInPage, lookArguments, lookInPage } = require('./spawn-asked-page.cjs');

const NAMED = 12, STAND_IN_BYTES = 4096, LOOK_WITHIN_MS = 300000;

function standInsOf(root) {
  const list = root && path.join(root, 'media.json');
  if (!list || !fs.existsSync(list)) return [];
  const said = JSON.parse(fs.readFileSync(list, 'utf8')), files = said.files ?? [];
  const isSmaller = ({ at, bytes }) => { const file = path.join(root, at); if (!fs.existsSync(file)) return false; const { size } = fs.statSync(file); return size !== bytes && size < STAND_IN_BYTES; };
  const names = new Map(files.map((one) => [one.at, one.names?.[0] ?? one.at]));
  const stood = said.standIns ?? files.filter((one) => one.kind !== 'set' && isSmaller(one)).map((one) => one.at), out = new Map(stood.map((at) => [at, names.get(at) ?? at]));
  for (const at of said.sets ?? []) {
    const file = path.join(root, at), maps = fs.existsSync(file) ? Object.values(JSON.parse(fs.readFileSync(file, 'utf8')).maps ?? {}) : [];
    if (maps.some((map) => out.has(map))) out.set(at, 'the maps of ' + at);
  }
  return [...out].map(([at, name]) => ({ at, name }));
}

function isComplete(root) {
  if (!root) return true;
  const site = path.join(root, 'game/site.mjs');
  if (!fs.existsSync(site)) return standInsOf(root).length === 0;
  return /\blasting:\s*true\b/.test(fs.readFileSync(site, 'utf8'));
}

const some = (list) => list.slice(0, NAMED).join(' | ') + (list.length > NAMED ? ' and ' + (list.length - NAMED) + ' more' : '');

function judgeAsked(parts, { standIns = [], loaded = [], isComplete: whole = true } = {}) {
  const names = new Map(standIns.map(({ at, name }) => [at, name])), at = (address) => address.replace(/^\.?\//, '');
  const faults = parts.flatMap((part) => part.faults.map((said) => part.name + ': ' + said));
  const stood = parts.map((part) => [part, part.reads.map(at).filter((one) => names.has(one)).map((one) => names.get(one))]).filter(([, lacks]) => lacks.length > 0);
  const shownIn = new Set(stood.flatMap(([, lacks]) => lacks)), besides = [...new Set(loaded.map(at).filter((one) => names.has(one)).map((one) => names.get(one)))].filter((name) => !shownIn.has(name));
  const nothing = parts.filter((part) => part.asked > 0 && part.seen < Math.min(part.asked, part.instances));
  const left = (part) => part.name + ': ' + (part.instances - part.seen) + ' of ' + part.instances + ' drawn leave no pixel';
  const lacking = [...stood.map(([part, lacks]) => part.name + ' shows a stand-in of ' + [...new Set(lacks)].join(', ') + (nothing.includes(part) ? ', and ' + (part.instances - part.seen) + ' of its ' + part.instances + ' leave no pixel' : '')), ...besides.map((name) => 'the page shows a stand-in of ' + name)];
  return {
    is: faults.length === 0 && (!whole || lacking.length === 0),
    said: (parts.length === 0 ? 'no part is in view, so only the programs of the passes were judged' : parts.reduce((sum, part) => sum + part.asked, 0) + ' things of ' + parts.length + ' parts are in view') + (faults.length ? '; ' + faults.length + ' are asked for and not drawn: ' + some(faults) : '') + (whole && lacking.length ? '; ' + lacking.length + ' parts of a site that says it is complete show stand-ins: ' + some(lacking) : ''),
    standIns: whole || standIns.length === 0 ? '' : standIns.length + ' files of this conversion are stand-ins, so its pictures are not the game\'s and its cost is too low' + (lacking.length ? '; in view: ' + some(lacking) : '; none is in view'),
    empty: nothing.length === 0 ? '' : some(nothing.map(left)),
  };
}

const requests = new WeakMap();
async function watchAsked(context) {
  const seen = new Set();
  requests.set(context, seen);
  context.on('request', (request) => seen.add(request.url()));
  await context.addInitScript(askedInPage);
}

async function checkAsked({ page, root, generation, check, name }) {
  let parts, late;
  try {
    parts = await Promise.race([page.evaluate(lookInPage, lookArguments(generation)), new Promise((_, fail) => { late = setTimeout(() => fail(new Error('no answer within ' + LOOK_WITHIN_MS / 1000 + ' s')), LOOK_WITHIN_MS); })]);
  } catch (error) {
    check('what is in view of the ' + name + ' is drawn', false, 'it could not be looked at: ' + String(error.stack ?? error).slice(0, 700));
    return null;
  } finally {
    clearTimeout(late);
  }
  const base = new URL('.', page.url()).href, loaded = [...(requests.get(page.context()) ?? [])].filter((url) => url.startsWith(base)).map((url) => decodeURIComponent(url.slice(base.length).replace(/[?#].*$/, '')));
  const judged = judgeAsked(parts, { standIns: standInsOf(root), loaded, isComplete: isComplete(root) });
  check('what is in view of the ' + name + ' is drawn', judged.is, judged.said);
  if (judged.standIns) console.log('STAND-INS ' + judged.standIns);
  if (judged.empty) console.log('NO PIXEL ' + judged.empty);
  return { parts, ...judged };
}

module.exports = { checkAsked, isComplete, judgeAsked, standInsOf, watchAsked };
