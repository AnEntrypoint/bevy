export const schema = { walked: "f32" };
export function step(t, dt) {
  if (t.player !== me || !pointer.down) return;
  t.at.x += dt;
  t.walker.walked += dt;
}
