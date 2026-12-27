const RESTART = "close every window of the browser and open it again";

export async function refusalOf(page = globalThis) {
  if (!page.isSecureContext) return ["This browser cannot draw the game at an address without https."];
  if (!page.navigator.gpu) return ["This browser cannot draw the game: open it in a current Chrome, Edge, Firefox or Safari."];
  let adapter = null;
  try { adapter = await page.navigator.gpu.requestAdapter({ powerPreference: "high-performance" }) ?? await page.navigator.gpu.requestAdapter(); } catch { adapter = null; }
  if (adapter === null) return ["This browser gives the page no graphics device.", "If its graphics process has just crashed, " + RESTART + ". If that does not help, WebGPU is off or the graphics card is blocked: chrome://gpu says why."];
  if ((adapter.info ?? adapter).isFallbackAdapter && !new URLSearchParams(page.location.search).has("software")) return ["This browser would draw the game without its graphics card, which can take more memory than the computer has.", "Turn on hardware acceleration in its settings (on Linux also Vulkan, in chrome://flags), then " + RESTART + "."];
  return null;
}
