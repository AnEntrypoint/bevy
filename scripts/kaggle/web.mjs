import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { fill, finishKernel, kaggle, must, pause, pushKernel, root, run } from './client.mjs'

const KERNEL = process.env.BEVY_KAGGLE_WEB_KERNEL ?? 'heclgang/bevy-web-profile'
const DATASET = process.env.BEVY_KAGGLE_WEB_DATASET ?? 'heclgang/bevy-web-builds'
const SCENARIOS = {
  first: { query: '', startMs: 3000, seconds: 25 },
  flight: { query: 'pose=flight&still=1&atlas=1', startMs: 0, seconds: 30 },
  cruise: { query: 'pose=cruise&still=1', startMs: 3000, seconds: 25 },
  turn: { query: 'pose=forest&still=1&turn=3', startMs: 3000, seconds: 20 },
}
const median = (values) => {
  const sorted = values.filter((value) => typeof value === 'number').sort((a, b) => a - b)
  return sorted.length ? (sorted[(sorted.length - 1) >> 1] + sorted[sorted.length >> 1]) / 2 : null
}

export const summarize = (results, rows = 25) => {
  const lines = []
  for (const scenario of results.scenarios) {
    const byArm = Object.keys(results.arms).map((arm) => [arm, results.runs.filter((entry) => entry.arm === arm && entry.scenario === scenario.name && entry.profile)])
    lines.push('## ' + scenario.name)
    const row = (label, read) => lines.push([label, ...byArm.map(([arm, runs]) => arm + ' ' + (median(runs.map(read)) ?? '-') + ' [' + runs.map(read).join(' ') + ']')].join(' | '))
    row('busy ms/s', (entry) => entry.profile.busy)
    row('executor self', (entry) => entry.profile.executorSelf)
    row('gc', (entry) => entry.profile.gc)
    for (const key of ['n', 'p50', 'p99', 'over33', 'over50', 'readyMs']) row(key, (entry) => entry[key])
    const names = new Set(byArm.flatMap(([, runs]) => runs.flatMap((entry) => Object.keys(entry.profile.systems))))
    const cost = (runs, name) => median(runs.map((entry) => entry.profile.systems[name] ?? 0)) ?? 0
    const ranked = [...names].map((name) => [name, ...byArm.map(([, runs]) => cost(runs, name))]).sort((a, b) => Math.max(...b.slice(1)) - Math.max(...a.slice(1)))
    for (const [name, ...costs] of ranked.slice(0, rows)) lines.push(costs.map((value) => value.toFixed(2).padStart(7)).join(' ') + '  ' + name.slice(0, 130))
  }
  return lines.join('\n')
}

const RELEASE_ARM = /^release:([0-9a-f]{40})$/
const released = (build) => RELEASE_ARM.exec(build)?.[1]

const stage = (arms) => {
  const dir = join(root, 'target/kaggle/dataset-web')
  rmSync(dir, { recursive: true, force: true })
  mkdirSync(dir, { recursive: true })
  must(run('tar', ['-czf', join(dir, 'tools.bundle'), 'scripts/hitch-scan.cjs', 'scripts/profile-systems.cjs', 'scripts/lib/wasm-names.cjs', 'scripts/serve-wasm.py', 'scripts/kaggle/browser.cjs', 'package.json', 'package-lock.json']), 'tar tools')
  for (const [name, build] of Object.entries(arms)) {
    if (released(build)) continue
    if (!existsSync(join(build, 'bevy-jayzee-wasm.names'))) throw new Error(build + ' has no names file')
    must(run('tar', ['-czf', join(dir, name + '.bundle'), '--exclude=./assets', '--exclude=./.complete', '-C', build, '.']), 'tar ' + name)
  }
  writeFileSync(join(dir, 'dataset-metadata.json'), JSON.stringify({ title: DATASET.split('/')[1].replaceAll('-', ' '), id: DATASET, licenses: [{ name: 'other' }] }, null, 2))
  return dir
}

const upload = async (dir) => {
  const exists = kaggle(['datasets', 'status', DATASET]).status === 0
  must(exists ? kaggle(['datasets', 'version', '-p', dir, '-m', new Date().toISOString(), '-q', '-d']) : kaggle(['datasets', 'create', '-p', dir, '-q']), 'dataset upload')
  for (const until = Date.now() + 1800000; Date.now() < until;) {
    await pause(15000)
    if (/ready/i.test(kaggle(['datasets', 'status', DATASET]).text)) return
  }
  throw new Error('the dataset never became ready')
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [mode, ...rest] = process.argv.slice(2)
  if (mode === 'summary') {
    console.log(summarize(JSON.parse(readFileSync(rest[0], 'utf8')), Number(rest[1] ?? 25)))
    process.exit(0)
  }
  const repeats = Number(mode)
  const scenarios = (rest[0] ?? '').split(',').map((name) => ({ name, ...SCENARIOS[name] }))
  const arms = Object.fromEntries(rest.slice(1).map((pair) => [pair.slice(0, pair.indexOf('=')), pair.slice(pair.indexOf('=') + 1)]))
  if (!repeats || !Object.keys(arms).length || scenarios.some((scenario) => scenario.query === undefined)) {
    console.error('usage: web.mjs <repeats> <first,flight,cruise,turn> <arm>=<build dir or release:commit>... | web.mjs summary <web-results.json> [rows]')
    process.exit(2)
  }
  await upload(stage(arms))
  const built = Object.fromEntries(Object.entries(arms).map(([name, build]) => [name, released(build) ?? (existsSync(join(build, 'built')) ? readFileSync(join(build, 'built'), 'utf8').trim() : 'local')]))
  const code = fill('web.py.tmpl', { ARMS: JSON.stringify(built), RELEASED: JSON.stringify(Object.keys(arms).filter((name) => released(arms[name]))), SCENARIOS: JSON.stringify(scenarios), REPEATS: String(repeats) })
  const version = pushKernel(KERNEL, code, [DATASET])
  console.log(JSON.stringify({ pushed: KERNEL, version, built, repeats, scenarios: scenarios.map((scenario) => scenario.name) }))
  const out = join(root, 'target/kaggle/web-v' + version)
  const state = await finishKernel(KERNEL, out)
  writeFileSync(join(out, 'kernel.py'), code)
  const file = join(out, 'web-results.json')
  console.log('KAGGLE-WEB ' + state + ' ' + out)
  if (existsSync(file)) {
    const results = JSON.parse(readFileSync(file, 'utf8'))
    if (results.failure) console.log('FAILURE ' + results.failure)
    console.log(JSON.stringify({ chrome: results.chrome, cpu: results.cpu, vulkan: results.vulkan }))
    for (const entry of results.runs.filter((run) => run.error)) console.log('RUN-ERROR ' + [entry.arm, entry.scenario, entry.repeat].join(' ') + ': ' + entry.error)
    console.log(summarize(results))
  }
  console.log('KAGGLE-WEB-DONE')
}
