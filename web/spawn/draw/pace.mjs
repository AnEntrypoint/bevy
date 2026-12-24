const FEW = 2, MANY = 12, LATE_MS = 250, FULL_MS = 100;
export const LONGEST_HOLD = 3;

export function isBehind(open, lag, isTimed) {
  if (!(open > FEW)) return false;
  return open > MANY || (isTimed ? open * lag > FULL_MS : lag > LATE_MS);
}
