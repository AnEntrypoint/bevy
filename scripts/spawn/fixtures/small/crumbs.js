let next = 0;
export function step() {
  if (time.now < next) return;
  next = time.now + 1;
  for (const t of having("spin", "at")) {
    spawn({
      block: true,
      at: [t.at.space, t.at.x + (Math.random() - .5) * 4, .15, t.at.z + 3 + Math.random() * 2],
      size: [.3, .3, .3],
      color: [.9, .12, 60],
      ends: time.now + 5,
    });
  }
}
