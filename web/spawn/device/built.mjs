const EVERY_MS = 250, KEPT = ["description", "device", "vendor", "architecture"];
let fullMs = 0, chip = null, watching = false;

const drawing = () => globalThis.__spawnDrawing?.() ?? { standIns: 0, building: 0, lost: [] };

export const nameOf = (info) => (info?.description || info?.device || [info?.vendor, info?.architecture].filter(Boolean).join(" ")) || "";

export function words(now, name, full) {
  const graphics = "Graphics chip: " + (name || "this browser does not say");
  const lost = now.lost.length > 0 ? ", " + now.lost.length + " parts could not be built" : "";
  if (full > 0) return graphics + ". Full picture after " + (full / 1000).toFixed(1) + " s" + lost;
  return graphics + ". Still building: " + now.standIns + " stand-ins" + lost;
}

export function watch(isShowing) {
  if (watching) return;
  watching = true;
  const look = () => {
    const now = drawing();
    if (isShowing() && now.standIns === 0 && now.building === 0) fullMs = performance.now();
    else setTimeout(look, EVERY_MS);
  };
  look();
}

export async function line(into) {
  into.textContent = words(drawing(), chip ?? "", fullMs);
  if (chip !== null) return;
  let adapter = null;
  try { adapter = await navigator.gpu.requestAdapter({ powerPreference: "high-performance" }); } catch { adapter = null; }
  chip = nameOf(adapter?.info ?? (KEPT.some((key) => adapter?.[key]) ? adapter : null));
  into.textContent = words(drawing(), chip, fullMs);
}
