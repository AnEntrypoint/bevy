import { existsSync, readFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fill, finishKernel, pushKernel, root } from './client.mjs'

const KERNEL = process.env.BEVY_KAGGLE_CHECK_KERNEL ?? 'heclgang/bevy-commit-check'
const [sha, build, target] = process.argv.slice(2)
if (!sha || !build || !target) {
  console.error('usage: check.mjs <commit> <commit whose released build it draws> <out dir>')
  process.exit(2)
}
const out = resolve(target)
const bases = Object.fromEntries(readFileSync(join(root, 'scripts/image-baseline.txt'), 'utf8').trim().split('\n').map((line) => line.split(/\s+/)))
const version = pushKernel(KERNEL, fill('check.py.tmpl', { SHA: sha, BUILD: build, BASES: JSON.stringify(bases) }))
console.log('CHECK-KERNEL ' + KERNEL + ' version ' + version)
const state = await finishKernel(KERNEL, out)
const file = join(out, 'check.json')
if (!existsSync(file)) {
  console.log('CHECK-ERROR the kernel ended ' + state + ' without a result')
  process.exit(3)
}
const result = JSON.parse(readFileSync(file, 'utf8'))
if (result.sha !== sha || !result.finished) {
  console.log('CHECK-ERROR ' + (result.failure ?? 'the kernel returned a result for ' + result.sha))
  process.exit(3)
}
console.log(result.lines.join('\n'))
console.log('CHECK-SECONDS ' + JSON.stringify(result.seconds))
process.exit(result.lines.some((line) => line.includes(' FAIL ')) ? 1 : 0)
