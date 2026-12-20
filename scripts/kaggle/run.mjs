import { spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..')
const KERNEL_REF = process.env.BEVY_KAGGLE_KERNEL ?? 'heclgang/bevy-dod-bench'
const REQUIRE_GPU = process.env.BEVY_KAGGLE_REQUIRE_GPU === '1'
const GPU = REQUIRE_GPU || process.env.BEVY_KAGGLE_GPU === '1'
const KAGGLE = process.env.KAGGLE_BIN ?? (existsSync('/data/cache/bin/kaggle') ? '/data/cache/bin/kaggle' : 'kaggle')
const POLL_MS = 120000
const RUN_WAIT_MS = 12.5 * 3600 * 1000
const pause = (ms) => new Promise((done) => setTimeout(done, ms))

const run = (command, args, options = {}) => {
  const done = spawnSync(command, args, { cwd: root, encoding: 'utf8', timeout: 600000, ...options })
  return { status: done.status, text: (done.stdout ?? '') + (done.stderr ?? '') }
}
const KAGGLE_PYTHON = join(dirname(realpathSync(KAGGLE === 'kaggle' ? spawnSync('which', ['kaggle'], { encoding: 'utf8' }).stdout.trim() : KAGGLE)), 'python')
const refreshToken = () => run(KAGGLE_PYTHON, ['-I', join(root, 'scripts/kaggle/refresh-token.py')], { cwd: '/tmp' })
const kaggle = (args) => {
  refreshToken()
  return run(KAGGLE, args)
}
const git = (args) => run('git', args).text.trim()

export const renderKernel = (arms, repeats, dir, benchArgs = ['bench-planet', '1000000', '120']) => {
  const template = readFileSync(join(root, 'scripts/kaggle/kernel.py.tmpl'), 'utf8')
  rmSync(dir, { recursive: true, force: true })
  mkdirSync(dir, { recursive: true })
  writeFileSync(join(dir, 'kernel.py'), template.replace('__ARMS__', JSON.stringify(arms)).replace('__BENCH_ARGS__', JSON.stringify(benchArgs)).replace('__REPEATS__', String(repeats)).replace('__REQUIRE_GPU__', REQUIRE_GPU ? '1' : '0').replace('__TESTS__', JSON.stringify(process.env.BEVY_KAGGLE_TESTS ? { commit: process.env.BEVY_KAGGLE_TESTS.split(':')[0], filter: process.env.BEVY_KAGGLE_TESTS.split(':')[1] ?? '' } : null)).replace('__SHORT__', process.env.BEVY_KAGGLE_STOCK === '1' ? '0' : '1').replace('__GPU_WARM__', String(Number(process.env.BEVY_KAGGLE_GPU_WARM ?? 262144))))
  writeFileSync(join(dir, 'kernel-metadata.json'), JSON.stringify({
    id: KERNEL_REF, title: KERNEL_REF.split('/')[1].replaceAll('-', ' '), code_file: 'kernel.py', language: 'python', kernel_type: 'script', is_private: true,
    enable_gpu: GPU, ...(GPU ? { machine_shape: 'NvidiaTeslaT4' } : {}), enable_internet: true, dataset_sources: [], competition_sources: [], kernel_sources: [], model_sources: [],
  }, null, 2) + '\n')
}

const waitAndFetch = async (version, ref = KERNEL_REF) => {
  const deadline = Date.now() + RUN_WAIT_MS
  let state = ''
  for (;;) {
    await pause(POLL_MS)
    state = (/KernelWorkerStatus\.(\w+)/.exec(kaggle(['kernels', 'status', ref]).text) ?? [])[1] ?? 'UNKNOWN'
    if (state === 'COMPLETE' || state === 'ERROR' || state === 'CANCEL_ACKNOWLEDGED') break
    if (Date.now() > deadline) throw new Error('kernel still ' + state)
  }
  const outDir = join(root, 'target/kaggle/' + ref.split('/')[1] + '-v' + version)
  rmSync(outDir, { recursive: true, force: true })
  mkdirSync(outDir, { recursive: true })
  const fetched = kaggle(['kernels', 'output', ref, '-p', outDir])
  return { state, outDir, fetched: fetched.status }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [mode = 'push', ...rest] = process.argv.slice(2)
  if (mode === 'bisect') {
    const [good, bad, filter, names, also = ''] = rest
    const ref = 'heclgang/bevy-test-bisect'
    const dir = join(root, 'target/kaggle/kernel-' + ref.split('/')[1])
    rmSync(dir, { recursive: true, force: true })
    mkdirSync(dir, { recursive: true })
    const source = readFileSync(join(root, 'scripts/kaggle/test-bisect.py'), 'utf8').replace('__GOOD__', git(['rev-parse', good])).replace('__BAD__', git(['rev-parse', bad]))
      .replace('__FILTER__', filter).replace('__TESTS__', JSON.stringify(names.split(','))).replace('__ALSO__', JSON.stringify(also ? also.split(',').map((commit) => git(['rev-parse', commit])) : []))
    writeFileSync(join(dir, 'kernel.py'), source)
    writeFileSync(join(dir, 'kernel-metadata.json'), JSON.stringify({ id: ref, title: 'bevy test bisect', code_file: 'kernel.py', language: 'python', kernel_type: 'script', is_private: true, enable_gpu: false, enable_internet: true, dataset_sources: [], competition_sources: [], kernel_sources: [], model_sources: [] }, null, 2) + '\n')
    const pushed = kaggle(['kernels', 'push', '-p', dir])
    const version = /Kernel version (\d+) successfully pushed/.exec(pushed.text)
    if (!version) throw new Error('bisect push failed: ' + pushed.text.slice(-600))
    console.error(JSON.stringify({ pushed: ref, version: Number(version[1]), good, bad, filter }))
    const meta = await waitAndFetch(version[1], ref)
    console.log(JSON.stringify({ ...meta, ref }))
    process.exit(0)
  }
  if (mode === 'probe') {
    const shape = rest[0] ?? 'NvidiaTeslaT4'
    const ref = 'heclgang/bevy-gpu-probe-' + shape.replace('NvidiaTesla', '').toLowerCase()
    const dir = join(root, 'target/kaggle/kernel-' + ref.split('/')[1])
    rmSync(dir, { recursive: true, force: true })
    mkdirSync(dir, { recursive: true })
    writeFileSync(join(dir, 'kernel.py'), readFileSync(join(root, 'scripts/kaggle/gpu-probe.py'), 'utf8'))
    writeFileSync(join(dir, 'kernel-metadata.json'), JSON.stringify({ id: ref, title: ref.split('/')[1].replaceAll('-', ' '), code_file: 'kernel.py', language: 'python', kernel_type: 'script', is_private: true, enable_gpu: true, machine_shape: shape, enable_internet: true, dataset_sources: [], competition_sources: [], kernel_sources: [], model_sources: [] }, null, 2) + '\n')
    const pushed = kaggle(['kernels', 'push', '-p', dir])
    const version = /Kernel version (\d+) successfully pushed/.exec(pushed.text)
    if (!version) throw new Error('probe push failed: ' + pushed.text.slice(-600))
    const meta = await waitAndFetch(version[1], ref)
    console.log(JSON.stringify({ ...meta, ref, shape }))
    process.exit(0)
  }
  if (mode === 'fetch') {
    const meta = await waitAndFetch(rest[0] ?? 'latest')
    console.log(JSON.stringify(meta))
    process.exit(0)
  }
  run('git', ['fetch', '-q', 'origin'])
  const base = git(['rev-parse', rest[0] ?? 'b9af9d6'])
  const fresh = git(['rev-parse', rest[1] ?? 'origin/main'])
  const repeats = Number(rest[2] ?? 4)
  const same = run('git', ['diff', '--quiet', base, fresh, '--', 'src/bench_planet.rs']).status === 0
  if (!same) console.error('src/bench_planet.rs differs between ' + base + ' and ' + fresh + '; the kernel patch anchors must still match both')
  const dir = join(root, 'target/kaggle/kernel-' + KERNEL_REF.split('/')[1])
  const arms = process.env.BEVY_KAGGLE_ARMS === 'none' ? [] : process.env.BEVY_KAGGLE_ARMS ? process.env.BEVY_KAGGLE_ARMS.split(',').map((pair) => pair.split('=')).map(([name, commit]) => [name, git(['rev-parse', commit])]) : [['base', base], ['new', fresh]]
  const benchArgs = process.env.BEVY_KAGGLE_BENCH_ARGS ? process.env.BEVY_KAGGLE_BENCH_ARGS.split(' ') : undefined
  renderKernel(arms, repeats, dir, benchArgs)
  const pushed = kaggle(['kernels', 'push', '-p', dir])
  const version = /Kernel version (\d+) successfully pushed/.exec(pushed.text)
  if (!version) throw new Error('kernel push failed: ' + pushed.text.slice(-600))
  console.error(JSON.stringify({ pushed: KERNEL_REF, version: Number(version[1]), arms, benchArgs, repeats, pushedAt: new Date().toISOString() }))
  const meta = await waitAndFetch(version[1])
  const summary = join(meta.outDir, 'summary.md')
  console.log(JSON.stringify({ ...meta, version: Number(version[1]), base, fresh, repeats }))
  if (existsSync(summary)) console.log(readFileSync(summary, 'utf8'))
}
