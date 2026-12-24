#!/usr/bin/env node
const cp = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');

const root = path.resolve(__dirname, '..');
const flag = (name) => process.argv.includes('--' + name);
const stateDir = process.env.TERRAIN_HOLES_STATE || '/workspace/tmp/bevy/next/terrain-holes-watch';
const queueFile = process.env.TERRAIN_HOLES_QUEUE || '/data/workspace/hyperagent/specs/queue/bevy.md';
const postStatus = process.env.TERRAIN_HOLES_STATUS !== '0';
const pollMs = Number(process.env.TERRAIN_HOLES_POLL_MS || 120000);
const repo = process.env.TERRAIN_HOLES_REPO || 'AnEntrypoint/bevy';
const ERROR_TRIES = 3;
const pidFile = path.join(stateDir, 'watch.pid');
const logFile = path.join(stateDir, 'watch.log');
const lastFile = path.join(stateDir, 'last.json');
const FAILURE_MARK = '0. dispatcher: BROWSER CHECK FAIL at ';
const CHECK_FILES = ['scripts/check-terrain-holes.sh', 'scripts/check-robustness.sh', 'scripts/check-present-floor.sh', 'scripts/check-horizon.py', 'scripts/check-images.sh', 'scripts/check-images.py', 'scripts/image-baseline.txt', 'scripts/run-probe.cjs', 'scripts/serve-wasm.py', 'scripts/lib/holes-probe.js', 'scripts/lib/robustness-probe.js', 'scripts/lib/pop-probe.js', 'scripts/lib/image-probe.js', 'scripts/check-play.sh', 'scripts/lib/play-probe.js', 'scripts/nostr-relay.cjs', 'scripts/kaggle/check.py.tmpl', 'scripts/kaggle/session.py', 'scripts/kaggle/browser.cjs'];
const buildFiles = fs.readFileSync(path.join(root, 'scripts/wasm-inputs.txt'), 'utf8').trim().split('\n');
fs.mkdirSync(stateDir, { recursive: true });

const log = (line) => fs.appendFileSync(logFile, new Date().toISOString() + ' ' + line + '\n');
const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const run = (command, args, timeout = 120000) => {
  const result = cp.spawnSync(command, args, { cwd: root, encoding: 'utf8', timeout, maxBuffer: 64 * 1024 * 1024 });
  return { status: result.status, out: String(result.stdout || '') + String(result.stderr || '') };
};
const alive = (pid) => { try { process.kill(pid, 0); return true; } catch { return false; } };
const runningPid = () => { try { const pid = Number(fs.readFileSync(pidFile, 'utf8')); return pid && alive(pid) ? pid : 0; } catch { return 0; } };

if (flag('ensure')) {
  if (!runningPid()) cp.spawn(process.execPath, [__filename], { cwd: root, detached: true, stdio: ['ignore', fs.openSync(logFile, 'a'), fs.openSync(logFile, 'a')], env: process.env }).unref();
  process.exit(0);
}

const setStatus = (sha, state, description) => {
  if (!postStatus) return;
  const posted = run('gh', ['api', '-X', 'POST', 'repos/' + repo + '/statuses/' + sha, '-f', 'state=' + state, '-f', 'context=terrain-holes', '-f', 'description=' + description.slice(0, 139)]);
  if (posted.status !== 0) log('status post failed for ' + sha + ': ' + posted.out.slice(0, 300));
};
const editQueue = (change) => {
  let text = '';
  try { text = fs.readFileSync(queueFile, 'utf8'); } catch { return; }
  const next = change(text.split('\n').filter((line) => !line.startsWith(FAILURE_MARK))).join('\n');
  if (next !== text) fs.writeFileSync(queueFile, next);
};
const reportFailure = (sha, reasons, out) => editQueue((lines) => [lines[0], FAILURE_MARK + sha.slice(0, 8) + ' (' + new Date().toISOString().slice(0, 16) + ' UTC, Kaggle T4): ' + reasons.join('; ').slice(0, 600) + '. Shots: ' + out + '/checks.tar.gz. Fix this before any other item.', ...lines.slice(1)]);

const same = (a, b, files) => run('git', ['diff', '--quiet', a, b, '--', ...files]).status === 0;
const lastChecked = () => { try { return JSON.parse(fs.readFileSync(lastFile, 'utf8')); } catch { return null; } };
const record = (ended) => {
  const last = lastChecked();
  const result = { ...ended, tries: last && last.sha === ended.sha ? (last.tries || 1) + 1 : 1 };
  fs.writeFileSync(path.join(stateDir, result.sha + '.json'), JSON.stringify(result) + '\n');
  fs.writeFileSync(lastFile, JSON.stringify(result) + '\n');
  fs.appendFileSync(path.join(stateDir, 'history.log'), [result.at, result.sha.slice(0, 12), result.result, ...result.lines].join(' | ') + '\n');
  log(result.sha + ' ' + result.result);
};

const buildFor = (sha) => {
  const listed = run('gh', ['run', 'list', '--repo', repo, '--workflow', 'planet-wasm.yml', '--limit', '40', '--json', 'headSha,status,conclusion']);
  if (listed.status !== 0) return { state: 'waiting' };
  const runs = JSON.parse(listed.out).filter((entry) => run('git', ['cat-file', '-e', entry.headSha + '^{commit}']).status === 0 && same(entry.headSha, sha, buildFiles));
  const published = run('gh', ['release', 'view', 'planet-builds', '--repo', repo, '--json', 'assets', '-q', '.assets[].name']).out;
  const ready = runs.find((entry) => published.includes('planet-' + entry.headSha + '.tar.gz'));
  if (ready) return { state: 'ready', sha: ready.headSha };
  return { state: runs.length && runs.every((entry) => entry.status === 'completed') ? 'failed' : 'waiting' };
};

const QUOTA_PAUSE_MS = 3 * 3600 * 1000;
let pausedUntil = 0;
const inOneLine = (text) => (text.split('\n').find((line) => /error|quota/i.test(line)) ?? text).replace(/\s+/g, ' ').trim().slice(0, 300);

const check = (sha, build) => {
  const out = path.join(stateDir, sha.slice(0, 12));
  log('checking ' + sha + ' with the build of ' + build + ' on Kaggle');
  setStatus(sha, 'pending', 'drawing on a Kaggle T4');
  const began = Date.now();
  const checked = run(process.execPath, ['scripts/kaggle/check.mjs', sha, build, out], 4 * 3600 * 1000);
  if (checked.status !== 0 && /quota of [\d.]+ hours reached/.test(checked.out)) {
    pausedUntil = Date.now() + QUOTA_PAUSE_MS;
    setStatus(sha, 'pending', 'waits for new Kaggle GPU hours');
    log(sha + ' waits: the Kaggle GPU hours are used up');
    return;
  }
  const lines = checked.out.split('\n').filter((line) => / (PASS|FAIL) /.test(line));
  const failures = lines.filter((line) => line.includes(' FAIL '));
  const result = { sha, build, at: new Date().toISOString(), minutes: Math.round((Date.now() - began) / 60000), result: checked.status === 0 ? 'pass' : failures.length ? 'fail' : 'error', lines: lines.length ? lines : [inOneLine(checked.out)], out };
  record(result);
  if (result.result === 'pass') {
    setStatus(sha, 'success', lines.length + ' browser checks passed on a Kaggle T4');
    editQueue((queue) => queue);
  } else {
    const reasons = failures.length ? failures : ['the check did not run: ' + result.lines[0]];
    setStatus(sha, failures.length ? 'failure' : 'error', reasons[0]);
    if (failures.length) reportFailure(sha, reasons, out);
  }
};

const visit = () => {
  if (Date.now() < pausedUntil) return;
  run('git', ['fetch', '-q', 'origin']);
  const tip = run('git', ['rev-parse', 'origin/main']).out.trim();
  const last = lastChecked();
  if (!/^[0-9a-f]{40}$/.test(tip) || (last && ((last.sha === tip && (last.result !== 'error' || (last.tries || 1) >= ERROR_TRIES)) || last.skippedTo === tip))) return;
  if (last && last.result !== 'error' && same(last.sha, tip, [...buildFiles, ...CHECK_FILES])) {
    fs.writeFileSync(lastFile, JSON.stringify({ ...last, skippedTo: tip }) + '\n');
    setStatus(tip, last.result === 'pass' ? 'success' : 'failure', 'draws the same as ' + last.sha.slice(0, 8) + ', which ended ' + last.result);
    log(tip + ' skipped: nothing the browser check reads changed since ' + last.sha);
    return;
  }
  const build = buildFor(tip);
  if (build.state === 'ready') check(tip, build.sha);
  if (build.state === 'failed') {
    record({ sha: tip, at: new Date().toISOString(), result: 'error', lines: ['no published viewer build'] });
    setStatus(tip, 'error', 'no published viewer build to check');
  }
};

const main = async () => {
  if (runningPid() && runningPid() !== process.pid) return;
  fs.writeFileSync(pidFile, String(process.pid));
  log('watcher started pid ' + process.pid);
  for (;;) {
    try { visit(); } catch (error) { log('visit failed: ' + (error.stack || error)); }
    await pause(pollMs);
  }
};
main();
