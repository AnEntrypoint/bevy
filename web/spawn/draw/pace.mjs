const FEW = 2, MANY = 12, LATE_MS = 250, FULL_MS = 100;
export const LONGEST_HOLD = 3;
const MOST_COMPILING_S = 180, QUIET_S = 3;

const SLOW_HZ = 45, RECOVERED_HZ = 55, JUDGED_FRAMES = 240, JUDGED_EVERY = 30;

export function slowness() {
  const frames = [];
  let at = 0, isSlow = false;
  return (dt) => {
    frames[at] = dt;
    at = (at + 1) % JUDGED_FRAMES;
    if (frames.length === JUDGED_FRAMES && at % JUDGED_EVERY === 0) {
      const middle = [...frames].sort((a, b) => a - b)[JUDGED_FRAMES >> 1];
      isSlow = middle > 1 / (isSlow ? RECOVERED_HZ : SLOW_HZ);
    }
    return isSlow;
  };
}

export function compileGate() {
  let building = 0, quiet = 0;
  return (isBuilding, dt) => {
    if (isBuilding) { building += dt; quiet = 0; }
    else if ((quiet += dt) >= QUIET_S) building = 0;
    return quiet >= QUIET_S || building > MOST_COMPILING_S;
  };
}

export function isBehind(open, lag, isTimed) {
  if (!(open > FEW)) return false;
  return open > MANY || (isTimed ? open * lag > FULL_MS : lag > LATE_MS);
}
