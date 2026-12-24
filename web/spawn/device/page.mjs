import * as device from "./device.mjs";
import { bring, Lost, needs } from "./progress.mjs";

const { setSite, begin, loading, fault } = device;
const NOT_FETCHED = /^(Failed to fetch|Load failed|NetworkError|error loading dynamically|Importing a module script failed)/i;

async function check() {
  if (!globalThis.isSecureContext) return "This browser cannot draw the game at an address without https.";
  if (!navigator.gpu) return "This browser cannot draw the game: open it in a current Chrome, Edge, Firefox or Safari.";
  let adapter = null;
  try { adapter = await navigator.gpu.requestAdapter({ powerPreference: "high-performance" }) ?? await navigator.gpu.requestAdapter(); } catch { adapter = null; }
  if (adapter === null) return "This browser cannot draw the game: turn on hardware acceleration in its settings.";
  return null;
}
async function run() {
  const lacks = await check();
  if (lacks !== null) return loading.fail(lacks);
  loading.say("Loading the game");
  await needs(["game/site.mjs", "game/load.mjs", "game/media.mjs", "game/previews.mjs"]);
  const { load, ...site } = (await import("../../game/site.mjs")).default;
  setSite(site);
  begin(document.getElementById("spawn-canvas"));
  await bring(load);
  const [{ start }, world] = await Promise.all([import("../core/start.mjs"), import("../../game/world.mjs")]);
  loading.say("Building the world");
  await start(world.default, { device, site });
  return undefined;
}
run().catch((error) => {
  fault(error);
  loading.fail(error instanceof Lost || (error instanceof TypeError && NOT_FETCHED.test(error.message)) ? "The game did not load: check the connection." : "The game did not start.");
});
