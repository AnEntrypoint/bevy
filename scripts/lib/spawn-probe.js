const errors = [];
const page = await context.newPage();
page.on("pageerror", (error) => errors.push("page: " + (error.stack || error)));
page.on("console", (line) => { if (line.type() === "error") errors.push("console: " + line.text()); });
page.on("response", (answer) => { if (answer.status() >= 400) errors.push("http " + answer.status() + ": " + answer.url()); });
let seen = null, picture = null, adapter = null, agent = null;
const began = Date.now(), limit = Number(probeEnv.HOLD_MS || 120000);
try {
  await page.goto(probeEnv.URL, { waitUntil: "load", timeout: 60000 });
  agent = await page.evaluate(async () => (navigator.userAgentData?.brands ?? []).map((b) => b.brand + " " + b.version).join(", ") || navigator.userAgent);
  adapter = await page.evaluate(async () => { const info = (await navigator.gpu?.requestAdapter())?.info; return info ? info.vendor + " " + info.architecture + " " + info.description : null; });
  while (Date.now() - began < limit) {
    seen = await page.evaluate(async () => { const { glass } = await import(new URL("spawn/device/device.mjs", location.href).href); return { drawn: glass.drawn, making: glass.making, saying: document.getElementById("spawn-loading")?.innerText.slice(0, 300) ?? "" }; });
    if (seen.drawn && !seen.making) break;
    await page.waitForTimeout(500);
  }
  await page.waitForTimeout(Number(probeEnv.SETTLE_MS || 2000));
  const png = await page.screenshot({ path: probeEnv.SHOT, timeout: 60000 });
  picture = await page.evaluate(async (base64) => {
    const bitmap = await createImageBitmap(await (await fetch("data:image/png;base64," + base64)).blob());
    const context2d = new OffscreenCanvas(bitmap.width, bitmap.height).getContext("2d"); context2d.drawImage(bitmap, 0, 0);
    const { data } = context2d.getImageData(0, 0, bitmap.width, bitmap.height), colours = new Set(); let sum = 0, squares = 0;
    for (let i = 0; i < data.length; i += 4) { colours.add((data[i] << 16) | (data[i + 1] << 8) | data[i + 2]); const light = (0.2126 * data[i] + 0.7152 * data[i + 1] + 0.0722 * data[i + 2]) / 255; sum += light; squares += light * light; }
    const count = data.length / 4; return { wide: bitmap.width, high: bitmap.height, colours: colours.size, contrast: Math.sqrt(Math.max(0, squares / count - (sum / count) ** 2)) };
  }, Buffer.from(png).toString("base64"));
  if (!seen?.drawn || seen.making) errors.push("no whole picture after " + Math.round((Date.now() - began) / 1000) + " s");
  if (picture.colours < 12 || picture.contrast < 0.02) errors.push("the picture is blank");
} catch (error) { errors.push("probe: " + (error.stack || error)); }
await page.close();
console.log("RESULT " + JSON.stringify({ ok: errors.length === 0, agent, adapter, seconds: Math.round((Date.now() - began) / 1000), seen, picture, errors: errors.slice(0, 12).map((e) => e.slice(0, 900)) }));
