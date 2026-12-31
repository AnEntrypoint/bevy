const RESTART = "close every window of the browser and open it again";

const softwareOnly = ["This browser would draw the game without its graphics card, which can take more memory than the computer has.", "Turn on hardware acceleration in its settings (on Linux also Vulkan, in chrome://flags), then " + RESTART + ". You can also go on without the card: it is slow.", "software"];

async function spareOf(gpu) {
  try { return await gpu.requestAdapter({ forceFallbackAdapter: true }); } catch { return null; }
}
function forces(gpu) {
  const ask = gpu.requestAdapter.bind(gpu);
  gpu.requestAdapter = (how) => ask({ ...how, forceFallbackAdapter: true });
}

export async function refusalOf(page = globalThis) {
  if (!page.isSecureContext) return ["This browser cannot draw the game at an address without https."];
  if (!page.navigator.gpu) return ["This browser cannot draw the game: open it in a current Chrome, Edge, Firefox or Safari."];
  let adapter = null;
  try { adapter = await page.navigator.gpu.requestAdapter({ powerPreference: "high-performance" }) ?? await page.navigator.gpu.requestAdapter(); } catch { adapter = null; }
  const asked = () => new URLSearchParams(page.location.search).has("software");
  if (adapter === null && await spareOf(page.navigator.gpu) !== null) {
    if (!asked()) return softwareOnly;
    forces(page.navigator.gpu);
    return null;
  }
  if (adapter === null) return ["This browser gives the page no graphics device.", "If its graphics process has just crashed, " + RESTART + ". If that does not help, WebGPU is off or the graphics card is blocked: chrome://gpu says why."];
  if ((adapter.info ?? adapter).isFallbackAdapter && !asked()) return softwareOnly;
  return null;
}
