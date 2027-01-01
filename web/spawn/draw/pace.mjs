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

const SCALE_FRAMES = 60, SCALE_OVER = 1.1, SCALE_UNDER = 0.85, SCALE_HELPED = 0.9, SCALE_HOLD = 10;

export function scaler(budgetMs, steps) {
  const times = [];
  let at = 0, before = 0, held = 0;
  return (ms) => {
    if (!(ms > 0) || times.push(ms) < SCALE_FRAMES) return steps[at];
    const middle = times.sort((a, b) => a - b)[SCALE_FRAMES >> 1];
    times.length = 0;
    const isIdleStep = before > 0 && middle > before * SCALE_HELPED;
    before = 0;
    if (held > 0) held--;
    if (isIdleStep) { at--; held = SCALE_HOLD; }
    else if (middle > budgetMs * SCALE_OVER && at < steps.length - 1 && held === 0) { before = middle; at++; }
    else if (at > 0 && middle * (steps[at - 1] / steps[at]) ** 2 < budgetMs * SCALE_UNDER) at--;
    return steps[at];
  };
}

export function scaleBudget(said) {
  if (said === null || said === undefined || said === "auto") return AUTO_BUDGET_MS;
  return +said > 0 ? +said : 0;
}
const AUTO_BUDGET_MS = 8;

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
