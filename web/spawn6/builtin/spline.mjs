const lineOf = (ctx, id) => ctx.world6.lineOf(typeof id === "string" ? id : id?.id);

export const splineLength = (ctx, id) => lineOf(ctx, id)?.length ?? 0;

export function sampleSpline(ctx, id, at, { space = "normalized", tangentAxis } = {}) {
  const line = lineOf(ctx, id);
  if (!line) return null;
  return line.sample(space === "distance" ? at : at * line.length, tangentAxis);
}

export function projectToSpline(ctx, id, point, { tangentAxis } = {}) {
  const line = lineOf(ctx, id);
  if (!line) return null;
  let p = point;
  if (typeof point === "string") {
    p = ctx.getObject(point)?.worldFeetPosition;
    if (!p) return null;
  }
  return Array.isArray(p) ? line.project(p[0], p[1], p[2], tangentAxis) : line.project(p.x, p.y ?? 0, p.z, tangentAxis);
}
