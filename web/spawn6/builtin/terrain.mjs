const smooth = (t) => { const c = t < 0 ? 0 : t > 1 ? 1 : t; return c * c * (3 - 2 * c); };

export function shore(height, level, { apron = 6, berm = 0.3, grade = 0.06, rejoin = 24, shelf = 2.2, shelfReach = 6, drop = 20, scale = 1 } = {}) {
  const h = (height - level) / scale;
  if (h >= rejoin || h <= -(shelfReach + drop)) return height;
  if (h >= 0) {
    const beach = h * grade + berm * smooth(h / apron);
    return level + scale * (beach + (h - beach) * smooth((h - apron) / (rejoin - apron)));
  }
  const d = -h, wade = shelf * smooth(d / shelfReach) * 0.5 + Math.min(d, shelfReach) * (shelf * 0.5 / shelfReach);
  return level - scale * (wade + (d - wade) * smooth((d - shelfReach) / drop));
}
