const FEW = 2, MANY = 12, LATE_MS = 250, FULL_MS = 100;
export const LONGEST_HOLD = 3;
const MOST_COMPILING_S = 180, QUIET_S = 3;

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
