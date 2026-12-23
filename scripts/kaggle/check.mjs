import { existsSync, readFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fill, finishKernel, pushKernel, root } from './client.mjs'

const KERNEL = process.env.BEVY_KAGGLE_CHECK_KERNEL ?? 'heclgang/bevy-commit-check'
const STEPS = ['play', 'terrain', 'images']
const [sha, build, target, ...asked] = process.argv.slice(2)
if (!sha || !build || !target) {
  console.error('usage: check.mjs <commit> <commit whose released build it draws> <out dir> [play] [terrain] [images]')
  process.exit(2)
}
const out = resolve(target)
const bases = Object.fromEntries(readFileSync(join(root, 'scripts/image-baseline.txt'), 'utf8').trim().split('\n').map((line) => line.split(/\s+/)))
const version = pushKernel(KERNEL, fill('check.py.tmpl', { SHA: sha, BUILD: build, BASES: JSON.stringify(bases), STEPS: JSON.stringify(asked.length ? asked : STEPS) }))
console.log('CHECK-KERNEL ' + KERNEL + ' version ' + version)
const state = await finishKernel(KERNEL, out)
const file = join(out, 'check.json')
if (!existsSync(file)) {
  console.log('CHECK-ERROR the kernel ended ' + state + ' without a result')
  process.exit(3)
}
const result = JSON.parse(readFileSync(file, 'utf8'))
const quiet = (text) => String(text).replace(/\b(PASS|FAIL)\b/g, (word) => word.toLowerCase()).replace(/\s+/g, ' ').slice(0, 360)
if (result.sha !== sha) {
  console.log('CHECK-ERROR the kernel returned a result for ' + result.sha)
  process.exit(3)
}
const failed = result.lines.some((line) => line.includes(' FAIL '))
if (failed || result.finished) {
  console.log(result.lines.join('\n'))
  console.log('CHECK-SECONDS ' + JSON.stringify(result.seconds))
}
if (!result.finished) console.log('CHECK-ERROR ' + quiet(result.failure ?? 'the kernel ended ' + state + ' before its checks did'))
process.exit(failed ? 1 : result.finished ? 0 : 3)
