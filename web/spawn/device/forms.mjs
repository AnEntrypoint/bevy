import { bitmapFrom } from "./vector.mjs";

const FORM = /^(side|contain|cover)=(\d+)(?:x(\d+))?$/, NEARLY = 0.8;
export function formOf(query) {
  for (const word of query.split("&")) {
    const m = FORM.exec(word);
    if (m === null) continue;
    const wide = +m[2], high = +(m[3] ?? m[2]);
    if (wide > 0 && high > 0) return { kind: m[1], wide, high };
  }
  return null;
}
export function sized(form, wide, high) {
  const across = form.wide / wide, down = form.high / high, by = Math.min(1, form.kind === "cover" ? Math.max(across, down) : Math.min(across, down));
  return [Math.max(1, Math.round(wide * by)), Math.max(1, Math.round(high * by))];
}
function fronted(wide, high, bytes) {
  const out = new Uint8Array(4 + bytes.length);
  out.set([wide & 255, wide >> 8, high & 255, high >> 8]);
  out.set(bytes, 4);
  return out;
}
const open = new Map();
function borrow(name, bytes) {
  let it = open.get(name);
  if (it === undefined) open.set(name, (it = { users: 0, picture: bitmapFrom(bytes) }));
  it.users++;
  return it;
}
function giveBack(name, it) {
  if (--it.users !== 0) return;
  open.delete(name);
  it.picture.then((picture) => picture.close(), () => {});
}
export async function formed(name, bytes, form) {
  const it = borrow(name, bytes);
  try {
    const picture = await it.picture, [wide, high] = sized(form, picture.width, picture.height);
    if (wide >= picture.width * NEARLY) return fronted(picture.width, picture.height, bytes);
    const sheet = new OffscreenCanvas(wide, high), pen = sheet.getContext("2d");
    pen.imageSmoothingQuality = "high";
    pen.drawImage(picture, 0, 0, wide, high);
    const small = await sheet.convertToBlob({ type: "image/png" });
    return fronted(picture.width, picture.height, new Uint8Array(await small.arrayBuffer()));
  } finally { giveBack(name, it); }
}
