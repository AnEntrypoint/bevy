import walk from "./lib/data/walk.yml";
import { clamp } from "builtin/math";
export function onInput(ctx, input) {
  const x = input.axes.moveX ?? 0, z = input.axes.moveZ ?? 0, length = clamp(Math.hypot(x, z), 1, 2);
  const speed = walk.speed / length, sin = input.axes.aimYawSin ?? 0, cos = input.axes.aimYawCos ?? 1;
  ctx.self.velocity.x = (x * cos - z * sin) * speed;
  ctx.self.velocity.z = (-x * sin - z * cos) * speed;
  if (input.pressed.jump && ctx.self.grounded) ctx.self.velocity.y = walk.jump;
}
