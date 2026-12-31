import "./canvases.mjs";
import * as device from "./device.mjs";
import { holdsPreviews } from "./site.mjs";
import { bring, Lost, needs } from "./progress.mjs";
import { refusalOf } from "./adapter.mjs";
import { notFetched } from "./again.mjs";
import { reasonOf } from "./faults.mjs";

const { setSite, begin, loading, fault } = device;

async function run() {
  const lacks = await refusalOf();
  if (lacks !== null) return loading.fail(...lacks);
  loading.say("Loading the game");
  await needs(["game/site.mjs", "game/load.mjs", "game/media.mjs", "game/previews.mjs"]);
  const { load, ...site } = (await import("../../game/site.mjs")).default;
  setSite(site);
  holdsPreviews(true);
  begin(document.getElementById("spawn-canvas"));
  await bring(load);
  const [{ start }, world] = await Promise.all([import("../core/start.mjs"), import("../../game/world.mjs")]);
  loading.say("Building the world");
  device.setBoards(world.default.config);
  await start(world.default, { device, site });
  return undefined;
}
run().catch((error) => {
  fault(error);
  loading.fail(error instanceof Lost || notFetched(error) ? "The game did not load: check the connection." : "The game did not start.", reasonOf(error));
});
