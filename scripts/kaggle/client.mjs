import { spawnSync } from 'node:child_process'
import { mkdirSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

export const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..')
const KAGGLE = process.env.KAGGLE_BIN ?? '/data/cache/bin/kaggle'
const POLL_MS = 30000
const WAIT_MS = 3 * 3600 * 1000
const ENDED = ['COMPLETE', 'ERROR', 'CANCEL_ACKNOWLEDGED']

export const pause = (ms) => new Promise((done) => setTimeout(done, ms))
export const run = (command, args, options = {}) => {
  const done = spawnSync(command, args, { cwd: root, encoding: 'utf8', timeout: 1800000, maxBuffer: 1 << 28, ...options })
  return { status: done.status, text: (done.stdout ?? '') + (done.stderr ?? '') }
}
export const must = (result, what) => {
  if (result.status !== 0) throw new Error(what + ': ' + result.text.slice(-800))
  return result.text
}
export const kaggle = (args) => {
  run(join(dirname(realpathSync(KAGGLE)), 'python'), ['-I', join(root, 'scripts/kaggle/refresh-token.py')], { cwd: '/tmp' })
  return run(KAGGLE, args)
}
export const fill = (template, values) => Object.entries({ SESSION: readFileSync(join(root, 'scripts/kaggle/session.py'), 'utf8').trimEnd(), ...values })
  .reduce((text, [name, value]) => text.replaceAll('__' + name + '__', () => value), readFileSync(join(root, 'scripts/kaggle', template), 'utf8'))

export const pushKernel = (id, code, datasets = [], { gpu = true } = {}) => {
  const name = id.split('/')[1]
  const dir = join(root, 'target/kaggle/kernel-' + name)
  rmSync(dir, { recursive: true, force: true })
  mkdirSync(dir, { recursive: true })
  writeFileSync(join(dir, 'kernel.py'), code)
  writeFileSync(join(dir, 'kernel-metadata.json'), JSON.stringify({ id, title: name.replaceAll('-', ' '), code_file: 'kernel.py', language: 'python', kernel_type: 'script', is_private: true, enable_gpu: gpu, ...(gpu ? { machine_shape: 'NvidiaTeslaT4' } : {}), enable_internet: true, dataset_sources: datasets, competition_sources: [], kernel_sources: [], model_sources: [] }, null, 2))
  let pushed = kaggle(['kernels', 'push', '-p', dir])
  for (const until = Date.now() + WAIT_MS; (!pushed.text.trim() || /Maximum batch [GC]PU session count|timed out|Connection|50[0-9] Server/.test(pushed.text)) && Date.now() < until;) {
    spawnSync('sleep', [String(POLL_MS / 1000)])
    pushed = kaggle(['kernels', 'push', '-p', dir])
  }
  const version = /Kernel version (\d+) successfully pushed/.exec(pushed.text)
  if (!version) throw new Error('kernel push failed: ' + pushed.text.slice(-800))
  return Number(version[1])
}
export const finishKernel = async (id, out) => {
  let state = 'UNKNOWN'
  for (const until = Date.now() + WAIT_MS; Date.now() < until && !ENDED.includes(state);) {
    await pause(POLL_MS)
    state = (/KernelWorkerStatus\.(\w+)/.exec(kaggle(['kernels', 'status', id]).text) ?? [])[1] ?? 'UNKNOWN'
  }
  rmSync(out, { recursive: true, force: true })
  mkdirSync(out, { recursive: true })
  for (let tries = 0; tries < 20 && kaggle(['kernels', 'output', id, '-p', out]).status !== 0; tries += 1) await pause(POLL_MS)
  return state
}
