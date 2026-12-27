import '../../spawn/device/canvases.mjs';
import { loading } from '../../spawn/device/shell.mjs';
import { setSite } from '../../spawn/device/site.mjs';
import { bring, Lost, needs } from '../../spawn/device/progress.mjs';
import { refusalOf } from '../../spawn/device/adapter.mjs';

export let running = null;

async function open() {
  loading.say('Loading the game');
  const lacks = await refusalOf();
  if (lacks !== null) return loading.fail(...lacks);
  await needs(['game/site.mjs', 'game/load.mjs', 'game/media.mjs', 'game/previews.mjs']);
  const { load, ...site } = (await import('../../game/site.mjs')).default;
  setSite(site);
  await bring(load);
  const [{ default: game }, { start }] = await Promise.all([import('../../game/world.mjs'), import('../start.mjs')]);
  running = await start(game, { canvas: document.getElementById('spawn-canvas'), site });
}

open().catch((error) => {
  console.error(error);
  if (error instanceof Lost) return loading.fail('The game did not load: check the connection.');
  const isGpu = error?.name === 'NoGraphics';
  return loading.fail(isGpu ? 'This browser cannot draw the game' : 'The game did not start', isGpu ? 'It needs WebGPU: a current Chrome, Edge, Safari or Firefox on a device with a graphics card.' : 'Something in it is broken. Trying again may help.');
});
