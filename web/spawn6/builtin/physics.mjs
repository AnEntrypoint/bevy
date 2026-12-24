import { createWorld, PhysicsWorld } from "../physics/worlds.mjs";

export { createWorld };

const isWorld = (one) => one instanceof PhysicsWorld;
const port = (ctx) => { const physics = ctx?.world6?.ports.physics; if (!physics) throw new Error("builtin/physics: the first argument is ctx or a world of createWorld"); return physics; };
const placeOf = (ctx) => ctx.world6.placeNameOf(ctx);

export function raycast(ctx, origin, direction, options) { return isWorld(ctx) ? ctx.raycast(origin, direction, options) : port(ctx).raycast(placeOf(ctx), origin, direction, options, ctx.row); }
export function overlapPoint(ctx, point, options) { return isWorld(ctx) ? ctx.overlapPoint(point, options) : port(ctx).overlapPoint(placeOf(ctx), point, options, ctx.row); }
export function overlapSegment(ctx, a, b, options) { return isWorld(ctx) ? ctx.overlapSegment(a, b, options) : port(ctx).overlapSegment(placeOf(ctx), a, b, options, ctx.row); }
export function traverseCheck(ctx, from, to, options) { return isWorld(ctx) ? ctx.traverseCheck(from, to, options) : port(ctx).traverseCheck(placeOf(ctx), from, to, options, ctx.row); }
export function jumpCheck(ctx, from, to, options) { return isWorld(ctx) ? ctx.jumpCheck(from, to, options) : port(ctx).jumpCheck(placeOf(ctx), from, to, options, ctx.row); }

export function getInputRay(ctx, input) {
  const axes = (input ?? (isWorld(ctx) ? null : ctx.row?.input))?.axes, x = axes?.pointerDirX, y = axes?.pointerDirY, z = axes?.pointerDirZ;
  if (Number.isFinite(x) && Number.isFinite(y) && Number.isFinite(z) && (x !== 0 || y !== 0 || z !== 0)) return { origin: { x: axes.pointerOriginX, y: axes.pointerOriginY, z: axes.pointerOriginZ }, direction: { x, y, z }, source: "pointer" };
  if (Number.isFinite(axes?.camPosX) && Number.isFinite(axes.aimPitchN)) {
    const pitch = axes.aimPitchN * Math.PI / 2, flat = Math.cos(pitch);
    return { origin: { x: axes.camPosX, y: axes.camPosY, z: axes.camPosZ }, direction: { x: -axes.aimYawSin * flat, y: Math.sin(pitch), z: -axes.aimYawCos * flat }, source: "camera" };
  }
  const view = isWorld(ctx) ? null : ctx.world6?.view;
  if (!view?.position) return null;
  const flat = Math.cos(view.pitch);
  return { origin: { x: view.position[0], y: view.position[1], z: view.position[2] }, direction: { x: -Math.sin(view.yaw) * flat, y: Math.sin(view.pitch), z: -Math.cos(view.yaw) * flat }, source: "camera" };
}
