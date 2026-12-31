const HEAD = 1024, LONGEST = 256;

const textOf = (bytes) => new TextDecoder().decode(bytes);

export const isVector = (bytes) => {
  const head = textOf(bytes.slice(0, HEAD)).trimStart();
  return head.startsWith("<svg") || (/^<(\?xml|!--|!DOCTYPE)/i.test(head) && /<svg[\s>]/.test(textOf(bytes)));
};

export function sizedVector(text) {
  const root = /<svg\b[^>]*>/.exec(text)?.[0];
  if (!root || (/\swidth\s*=\s*["'][\d.]+(px)?["']/.test(root) && /\sheight\s*=\s*["'][\d.]+(px)?["']/.test(root))) return text;
  const box = /\sviewBox\s*=\s*["']\s*[-\d.eE]+[\s,]+[-\d.eE]+[\s,]+([\d.eE]+)[\s,]+([\d.eE]+)/.exec(root);
  const [wide, high] = box ? [+box[1], +box[2]] : [1, 1], by = LONGEST / Math.max(wide, high);
  const bare = root.replace(/\s(width|height)\s*=\s*(["'])[^"']*\2/g, "");
  return text.replace(root, () => bare.replace("<svg", `<svg width="${Math.max(1, Math.round(wide * by))}" height="${Math.max(1, Math.round(high * by))}"`));
}

export async function bitmapFrom(bytes, more) {
  const asked = more ? [more] : [];
  if (!isVector(bytes) || !globalThis.Image) return createImageBitmap(new Blob([bytes]), ...asked);
  const at = URL.createObjectURL(new Blob([sizedVector(textOf(bytes))], { type: "image/svg+xml" }));
  try {
    const picture = new Image();
    picture.src = at;
    await picture.decode();
    return await createImageBitmap(picture, ...asked);
  } finally { URL.revokeObjectURL(at); }
}
