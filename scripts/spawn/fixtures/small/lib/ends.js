export const schema = "time";
export function step(t, dt) {
  if (t.ends > 0 && time.now >= t.ends) destroy(t);
}
