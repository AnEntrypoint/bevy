const { pow, sin, cos, sqrt, PI } = Math;
const into = (p) => (t) => pow(t, p);
const out = (p) => (t) => 1 - pow(1 - t, p);
const both = (p) => (t) => (t < 0.5 ? pow(2 * t, p) / 2 : 1 - pow(2 - 2 * t, p) / 2);

export const linear = (t) => t;
export const easeInQuad = into(2), easeOutQuad = out(2), easeInOutQuad = both(2);
export const easeInCubic = into(3), easeOutCubic = out(3), easeInOutCubic = both(3);
export const easeInQuart = into(4), easeOutQuart = out(4), easeInOutQuart = both(4);
export const easeInQuint = into(5), easeOutQuint = out(5), easeInOutQuint = both(5);
export const easeInSine = (t) => 1 - cos((t * PI) / 2);
export const easeOutSine = (t) => sin((t * PI) / 2);
export const easeInOutSine = (t) => (1 - cos(PI * t)) / 2;
export const easeInExpo = (t) => (t <= 0 ? 0 : pow(2, 10 * t - 10));
export const easeOutExpo = (t) => (t >= 1 ? 1 : 1 - pow(2, -10 * t));
export const easeInOutExpo = (t) => (t <= 0 ? 0 : t >= 1 ? 1 : t < 0.5 ? pow(2, 20 * t - 10) / 2 : 1 - pow(2, 10 - 20 * t) / 2);
export const easeInCirc = (t) => 1 - sqrt(1 - t * t);
export const easeOutCirc = (t) => sqrt(1 - (t - 1) * (t - 1));
export const easeInOutCirc = (t) => (t < 0.5 ? (1 - sqrt(1 - 4 * t * t)) / 2 : (1 + sqrt(1 - (2 - 2 * t) * (2 - 2 * t))) / 2);

export function easeOutBounce(t) {
  const n = 7.5625, d = 2.75;
  if (t < 1 / d) return n * t * t;
  if (t < 2 / d) return n * (t -= 1.5 / d) * t + 0.75;
  if (t < 2.5 / d) return n * (t -= 2.25 / d) * t + 0.9375;
  return n * (t -= 2.625 / d) * t + 0.984375;
}
