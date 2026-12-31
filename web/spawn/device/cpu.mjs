const SPANS = 8;

function quarterEllipse(across, down) {
  if (!(across > 0 && down > 0)) return 0;
  let length = 0, x = across, y = 0;
  for (let span = 1; span <= SPANS; span++) {
    const turn = Math.PI / 2 * span / SPANS, nextX = across * Math.cos(turn), nextY = down * Math.sin(turn);
    length += Math.hypot(nextX - x, nextY - y); x = nextX; y = nextY;
  }
  return length;
}

const written = { "boxes/arc.c": Object.freeze({ arc: quarterEllipse }) };
export const sources = Object.keys(written);
const byName = new Map(sources.map((path) => [path.slice(path.lastIndexOf("/") + 1), written[path]]));

export function cpu(file) {
  const made = byName.get(file.slice(file.lastIndexOf("/") + 1));
  if (!made) throw new Error(`cpu("${file}"): bevy has no replacement for this C source`);
  return () => made;
}
