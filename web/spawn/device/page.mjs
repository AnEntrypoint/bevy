import * as device from "./device.mjs";

const { setSite, begin, loading } = device;

const NEEDS = "It is drawn with WebGPU. Open it in a current Chrome, Edge or Firefox, or in Safari 26 or later.";
async function check() {
  if (!globalThis.isSecureContext) return ["This page is not secure", "The browser only draws this game on an https address."];
  if (!navigator.gpu) return ["This browser cannot draw the game", NEEDS];
  let adapter = null;
  try { adapter = await navigator.gpu.requestAdapter({ powerPreference: "high-performance" }) ?? await navigator.gpu.requestAdapter(); } catch { adapter = null; }
  if (adapter === null) return ["The graphics of this device are not available", "The browser found no graphics card it may use. Turn on hardware acceleration in its settings or update the graphics driver, then try again."];
  return null;
}
async function run() {
  const lacks = await check();
  if (lacks !== null) return loading.fail(...lacks);
  loading.say("Loading the game");
  const site = (await import("../../game/site.mjs")).default;
  setSite(site);
  begin(document.getElementById("spawn-canvas"));
  const [{ start }, world] = await Promise.all([import("../core/start.mjs"), import("../../game/world.mjs")]);
  loading.say("Building the world");
  await start(world.default, { device, site });
  return undefined;
}
run().catch((error) => {
  console.error(error);
  const offline = error instanceof TypeError && /fetch|import|load/i.test(error.message);
  loading.fail(offline ? "The game did not load" : "The game could not start", offline ? "Part of it could not be fetched. Check the connection and try again." : String(error?.message ?? error).slice(0, 400));
});
