export const schema = { rate: "f32" };
export const starts = { rate: 1 };
export function step(t, dt) {
  t.rotation.y += t.spin.rate * dt;
}
