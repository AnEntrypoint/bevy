import { loading, fault } from '../../spawn/device/shell.mjs';
import { setSite } from '../../spawn/device/site.mjs';

export let running = null;

async function open() {
  loading.say('Loading the game');
  const [{ default: site }, { default: game }] = await Promise.all([import('../../game/site.mjs'), import('../../game/world.mjs')]);
  setSite(site);
  const { start } = await import('../start.mjs');
  running = await start(game, { canvas: document.getElementById('spawn-canvas'), site });
}

open().catch((error) => {
  fault(error);
  const isGpu = error?.name === 'NoGraphics';
  loading.fail(isGpu ? 'This browser cannot draw the game' : 'The game did not start', isGpu ? 'It needs WebGPU: a current Chrome, Edge, Safari or Firefox on a device with a graphics card.' : String(error?.message ?? error).slice(0, 300));
});
