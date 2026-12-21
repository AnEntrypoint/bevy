#!/usr/bin/env node
const cp = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');

const root = path.resolve(__dirname, '..');
const arg = (name, fallback) => { const hit = process.argv.find((a) => a.startsWith('--' + name + '=')); return hit ? hit.slice(name.length + 3) : fallback; };
const flag = (name) => process.argv.includes('--' + name);
const stateDir = process.env.TERRAIN_HOLES_STATE || '/workspace/tmp/bevy/next/terrain-holes-watch';
const queueFile = arg('queue', process.env.TERRAIN_HOLES_QUEUE || '/data/workspace/hyperagent/specs/queue/bevy.md');
const postStatus = arg('status', '1') !== '0';
const onlySha = arg('sha', '');
const pollMs = Number(arg('poll-ms', process.env.TERRAIN_HOLES_POLL_MS || 120000));
const gate = process.env.GATE_TICKET || '/workspace/hyperagent/scripts/gate-ticket.cjs';
const repo = process.env.TERRAIN_HOLES_REPO || 'AnEntrypoint/bevy';
const pidFile = path.join(stateDir, 'watch.pid');
const logFile = path.join(stateDir, 'watch.log');
fs.mkdirSync(stateDir, { recursive: true });

const log = (line) => fs.appendFileSync(logFile, new Date().toISOString() + ' ' + line + '\n');
const run = (command, args, timeout, env) => {
  const result = cp.spawnSync(command, args, { cwd: root, encoding: 'utf8', timeout: timeout || 600000, maxBuffer: 64 * 1024 * 1024, env: { ...process.env, ...env } });
  return { status: result.status, out: String(result.stdout || '') + String(result.stderr || '') };
};
const alive = (pid) => { try { process.kill(pid, 0); return true; } catch { return false; } };
const runningPid = () => { try { const pid = Number(fs.readFileSync(pidFile, 'utf8')); return pid && alive(pid) ? pid : 0; } catch { return 0; } };

if (flag('ensure')) {
  if (runningPid()) process.exit(0);
  const child = cp.spawn(process.execPath, [__filename], { cwd: root, detached: true, stdio: ['ignore', fs.openSync(logFile, 'a'), fs.openSync(logFile, 'a')], env: process.env });
  child.unref();
  process.exit(0);
}

const resultFile = (sha) => path.join(stateDir, sha + '.json');
const done = (sha) => fs.existsSync(resultFile(sha));

const setStatus = (sha, state, description) => {
  if (!postStatus) return;
  const r = run('gh', ['api', '-X', 'POST', 'repos/' + repo + '/statuses/' + sha, '-f', 'state=' + state, '-f', 'context=terrain-holes', '-f', 'description=' + description.slice(0, 139)], 60000);
  if (r.status !== 0) log('status post failed for ' + sha + ': ' + r.out.slice(0, 300));
};

const reportFailure = (sha, lines, out) => {
  const failing = lines.filter((line) => line.includes('FAIL')).map((line) => line.replace(/^TERRAIN-HOLES FAIL /, '')).join('; ');
  const entry = '0. dispatcher: TERRAIN HOLES FAIL at ' + sha.slice(0, 8) + ' (' + new Date().toISOString().slice(0, 16) + ' UTC, per-commit check): ' + failing.slice(0, 600) + '. Shots and summary: ' + out + '. Fix the terrain before any other item.';
  let text = '';
  try { text = fs.readFileSync(queueFile, 'utf8'); } catch {}
  const lines_ = text.split('\n');
  const at = lines_.findIndex((line, index) => index > 0 && line.trim() === '') + 1;
  lines_.splice(at > 0 ? at : lines_.length, 0, entry);
  fs.writeFileSync(queueFile, lines_.join('\n'));
};

const checkingFile = path.join(stateDir, 'checking');
const buildRunning = () => run('pgrep', ['-u', String(process.getuid()), '-x', 'rustc'], 10000).status === 0;
const waitForBuilds = async () => {
  const until = Date.now() + 45 * 60000;
  while (buildRunning() && Date.now() < until) await new Promise((resolve) => setTimeout(resolve, 30000));
};

const clearFailure = (sha) => {
  let text = '';
  try { text = fs.readFileSync(queueFile, 'utf8'); } catch { return; }
  const kept = text.split('\n').filter((line) => !line.startsWith('0. dispatcher: TERRAIN HOLES FAIL at ' + sha.slice(0, 8)));
  if (kept.join('\n') !== text) fs.writeFileSync(queueFile, kept.join('\n'));
};

const check = async (sha) => {
  const out = path.join(stateDir, sha.slice(0, 12));
  log('checking ' + sha);
  const prefetch = run('bash', ['scripts/prefetch-wasm.sh', sha], 1800000);
  if (!/PREFETCH (CACHED|DOWNLOADED)/.test(prefetch.out)) {
    const why = (prefetch.out.trim().split('\n').pop() || 'prefetch failed').slice(0, 200);
    fs.writeFileSync(resultFile(sha), JSON.stringify({ sha, at: new Date().toISOString(), result: 'error', why }) + '\n');
    setStatus(sha, 'error', 'no planet-wasm artifact to check: ' + why);
    log('prefetch failed for ' + sha + ': ' + why);
    return;
  }
  await waitForBuilds();
  fs.writeFileSync(checkingFile, sha);
  const checked = run(process.execPath, [gate, 'run', 'bevy-terrain-holes-' + sha.slice(0, 8), '--', 'bash', 'scripts/check-terrain-holes.sh', sha, out], 3600000, { GATE_EXCLUSIVE: '1' });
  fs.rmSync(checkingFile, { force: true });
  const lines = checked.out.split('\n').filter((line) => line.startsWith('TERRAIN-HOLES'));
  const passed = checked.status === 0 && lines.length > 0 && lines.every((line) => line.startsWith('TERRAIN-HOLES PASS'));
  const ran = lines.length > 0;
  const result = { sha, at: new Date().toISOString(), result: passed ? 'pass' : ran ? 'fail' : 'error', rc: checked.status, lines: ran ? lines : [checked.out.trim().split('\n').slice(-2).join(' ').slice(0, 300)], out };
  fs.writeFileSync(resultFile(sha), JSON.stringify(result) + '\n');
  fs.appendFileSync(path.join(stateDir, 'history.log'), [result.at, sha.slice(0, 12), result.result, ...lines].join(' | ') + '\n');
  if (passed) {
    const worst = Math.max(0, ...lines.map((line) => Number((line.match(/sustained ([0-9.]+)/) || [])[1] || 0)));
    setStatus(sha, 'success', 'no sustained terrain holes in 8 scenario runs (worst held ' + worst + ')');
    clearFailure(sha);
  } else if (ran) {
    setStatus(sha, 'failure', 'terrain holes: ' + lines.find((line) => line.includes('FAIL')).replace('TERRAIN-HOLES FAIL ', ''));
    reportFailure(sha, lines, out);
  } else {
    setStatus(sha, 'error', 'the terrain holes check did not run: ' + result.lines[0]);
    reportFailure(sha, ['TERRAIN-HOLES FAIL the per-commit check did not run: ' + result.lines[0]], out);
  }
  log(sha + ' ' + result.result);
};

const pendingRuns = () => {
  run('git', ['fetch', '-q', 'origin'], 120000);
  const listed = run('gh', ['run', 'list', '--repo', repo, '--workflow', 'planet-wasm.yml', '--branch', 'main', '--limit', '20', '--json', 'databaseId,headSha,status,conclusion,createdAt'], 60000);
  if (listed.status !== 0) { log('gh run list failed: ' + listed.out.slice(0, 200)); return { ready: [], waiting: 0 }; }
  const runs = JSON.parse(listed.out).sort((a, b) => a.createdAt.localeCompare(b.createdAt));
  const sinceFile = path.join(stateDir, 'since');
  if (!fs.existsSync(sinceFile)) {
    const newest = runs.filter((r) => r.status === 'completed').pop();
    fs.writeFileSync(sinceFile, newest ? newest.createdAt : new Date().toISOString());
  }
  const since = fs.readFileSync(sinceFile, 'utf8').trim();
  const wanted = runs.filter((r) => (onlySha ? r.headSha.startsWith(onlySha) : r.createdAt >= since) && !done(r.headSha));
  return { ready: wanted.filter((r) => r.status === 'completed'), waiting: wanted.filter((r) => r.status !== 'completed').length };
};

const main = async () => {
  if (!flag('once')) {
    if (runningPid() && runningPid() !== process.pid) process.exit(0);
    fs.writeFileSync(pidFile, String(process.pid));
  }
  log('watcher started' + (flag('once') ? ' (once)' : '') + ' pid ' + process.pid);
  for (;;) {
    const { ready, waiting } = pendingRuns();
    for (const r of ready) {
      if (r.conclusion === 'success') await check(r.headSha);
      else {
        fs.writeFileSync(resultFile(r.headSha), JSON.stringify({ sha: r.headSha, at: new Date().toISOString(), result: 'no-artifact', conclusion: r.conclusion }) + '\n');
        log(r.headSha + ' planet-wasm ' + r.conclusion + ': nothing to check');
      }
    }
    if (flag('once') && waiting === 0) break;
    await new Promise((resolve) => setTimeout(resolve, pollMs));
  }
  log('watcher finished');
};
main();
