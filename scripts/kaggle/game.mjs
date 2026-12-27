import { execFileSync } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fill, finishKernel, kaggle, must, pause, pushKernel, root, run } from './client.mjs'

const KERNEL = process.env.BEVY_KAGGLE_GAME_KERNEL ?? 'heclgang/bevy-game-match'
const DATASET = process.env.BEVY_KAGGLE_GAME_DATASET ?? 'heclgang/bevy-game-build'
const TOOLS = ['scripts/game-full-match-witness.cjs', 'scripts/static-serve.cjs', 'scripts/kaggle/browser.cjs', 'package.json', 'package-lock.json']
const RENDERER = process.env.GAME_RENDERER ?? 'webgpu'
const GAME = process.env.GAME_PACK ?? 'moba'
const PLANET = process.env.GAME_PLANET ?? '1'
const ENDING = process.env.GAME_ENDING ?? ''
const PACKED = ['packs/' + GAME + '/' + GAME + '.osdt', 'packs/' + GAME + '/attr_rules.txt', 'index.html', 'renderer.mjs', 'bevy-game-wasm.js', 'bevy-game-wasm_bg.wasm', 'bevy-game-gl.js', 'bevy-game-gl_bg.wasm', 'site.mjs', 'boot.mjs', 'gpu-pace.mjs', 'whole-wasm.mjs', 'sizes.json', 'bevy-game-bare.js', 'bevy-game-bare_bg.wasm', 'planet-host.mjs', 'pump-worker.js', 'planet-terrain.gz.bin', 'assets/rts/models']
const READY_MS = 1800000
const SCRIPTS = TOOLS.filter((name) => name.endsWith('.cjs')).concat('scripts/profile-systems.cjs', 'scripts/wasm-strip.cjs', 'scripts/lib/wasm-names.cjs')

const [buildArg, outArg] = process.argv.slice(2)
const minutes = Number(process.env.FULL_MATCH_MINUTES ?? 12)
if (!buildArg || !(minutes > 0) || !['webgpu', 'webgl2'].includes(RENDERER) || !['moba', 'bota'].includes(GAME) || !['0', '1'].includes(PLANET) || !['', 'leave', 'ancient'].includes(ENDING)) {
  console.error('usage: [FULL_MATCH_MINUTES=12] [GAME_RENDERER=webgpu|webgl2] [GAME_PACK=moba|bota] [GAME_PLANET=1|0] [GAME_ENDING=leave|ancient] game.mjs <game build dir | release:commit | best:commit> [out dir]')
  process.exit(2)
}
const [, kind, released] = /^(release|best):([0-9a-f]{40})$/.exec(buildArg) ?? []
const asset = kind === 'best' ? 'game-release-' + released : 'game-' + released
const build = resolve(buildArg)
if (ENDING === 'leave' && !released) {
  console.error('GAME_ENDING=leave needs the checkout of a released build, for its web/shell and web/vendor')
  process.exit(2)
}
const missing = released ? [] : PACKED.filter((name) => !existsSync(join(build, name)))
if (missing.length) {
  console.error(build + ' is not a packed game build, missing: ' + missing.join(', '))
  process.exit(2)
}

const stage = () => {
  const dir = join(root, 'target/kaggle/dataset-game')
  rmSync(dir, { recursive: true, force: true })
  mkdirSync(dir, { recursive: true })
  must(run('tar', ['-czf', join(dir, 'tools.bundle'), '--owner=0', '--group=0', '--numeric-owner', ...TOOLS]), 'tar tools')
  must(run('tar', ['-czhf', join(dir, 'game.bundle'), '--owner=0', '--group=0', '--numeric-owner', '-C', build, '.']), 'tar build')
  writeFileSync(join(dir, 'dataset-metadata.json'), JSON.stringify({ title: DATASET.split('/')[1].replaceAll('-', ' '), id: DATASET, licenses: [{ name: 'other' }] }, null, 2))
  return dir
}

const upload = async (dir) => {
  const exists = kaggle(['datasets', 'status', DATASET]).status === 0
  must(exists ? kaggle(['datasets', 'version', '-p', dir, '-m', new Date().toISOString(), '-q', '-d']) : kaggle(['datasets', 'create', '-p', dir, '-q']), 'dataset upload')
  for (const until = Date.now() + READY_MS; Date.now() < until;) {
    await pause(15000)
    if (/ready/i.test(kaggle(['datasets', 'status', DATASET]).text)) return
  }
  throw new Error('the dataset never became ready')
}

const built = released ?? (existsSync(join(build, 'built')) ? readFileSync(join(build, 'built'), 'utf8').trim() : 'local')
if (!/^[\w.-]+$/.test(built)) throw new Error('the built file of ' + build + ' is not a commit')
if (!released) await upload(stage())
const packedScripts = () => execFileSync('tar', ['-cz', '--owner=0', '--group=0', '--numeric-owner', ...SCRIPTS], { cwd: root }).toString('base64')
const code = fill('game.py.tmpl', { BUILT: built, RELEASED: released ? asset : '', SCRIPTS: released ? packedScripts() : '', MINUTES: String(minutes), RENDERER, GAME, PLANET, ENDING })
const version = pushKernel(KERNEL, code, released ? [] : [DATASET])
console.log('GAME-KERNEL ' + KERNEL + ' version ' + version)
const out = resolve(outArg ?? join(root, 'target/kaggle/game-' + GAME + '-' + RENDERER + (PLANET === '0' ? '-bare' : '') + '-v' + version))
const state = await finishKernel(KERNEL, out)
const file = join(out, 'game.json')
if (!existsSync(file)) {
  console.log('GAME-ERROR the kernel ended ' + state + ' without a result')
  process.exit(3)
}
const result = JSON.parse(readFileSync(file, 'utf8'))
const shots = join(out, 'full-match')
if (existsSync(join(out, 'full-match.tar.gz'))) {
  mkdirSync(shots, { recursive: true })
  must(run('tar', ['-xzf', join(out, 'full-match.tar.gz'), '-C', shots]), 'unpacking the shots')
}
console.log(result.lines.join('\n'))
console.log('GAME-MACHINE ' + JSON.stringify({ chrome: result.chrome, cpu: result.cpu, vulkan: result.vulkan, seconds: result.seconds }))
console.log('GAME-SHOTS ' + shots)
if (!result.finished) {
  console.log('GAME-ERROR ' + (result.failure ?? 'the kernel did not finish'))
  process.exit(3)
}
process.exit(result.lines.some((line) => line.startsWith('FULL_MATCH FAIL')) ? 1 : 0)
