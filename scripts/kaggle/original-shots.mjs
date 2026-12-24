import { readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { fill, finishKernel, pushKernel, root } from './client.mjs'

const KERNEL = process.env.BEVY_KAGGLE_SHOTS_KERNEL ?? 'heclgang/spawn-original-shots'
const PLAYED = /https:\/\/www\.spawn\.co\/@[\w-]+\/[\w-]+@dev/

const games = process.argv.slice(2).map((dir) => {
  const address = PLAYED.exec(readFileSync(join(dir, 'AGENTS.md'), 'utf8'))?.[0]
  if (!address) throw new Error(dir + '/AGENTS.md names no page of the game')
  return { name: dir.split('/').filter(Boolean).at(-1), address }
})
if (!games.length) {
  console.error('usage: original-shots.mjs <game folder>...')
  process.exit(2)
}
const code = fill('original-shots.py.tmpl', { GAMES: JSON.stringify(games), PROBE: readFileSync(join(root, 'scripts/kaggle/original-shots-page.cjs'), 'utf8') })
const version = pushKernel(KERNEL, code, [], { gpu: false })
console.log(JSON.stringify({ pushed: KERNEL, version, games: games.map((game) => game.name) }))
const out = join(root, 'target/kaggle/original-shots-v' + version)
console.log('ORIGINAL-SHOTS ' + (await finishKernel(KERNEL, out)) + ' ' + out)
console.log(readdirSync(out).join('\n'))
