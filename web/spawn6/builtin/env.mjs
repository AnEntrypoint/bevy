export function envAt(ctx, point) {
  const p = Array.isArray(point) ? { x: point[0], y: point[1], z: point[2] } : point;
  return ctx.world6.envAt(ctx.world6.placeOf(ctx), p.x, p.y, p.z);
}
