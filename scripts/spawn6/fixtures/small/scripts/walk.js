import walk from "./lib/data/walk.yml";
import { clamp } from "builtin/math";
export function onInput(ctx, input) {
  const { yaw } = ctx.self.view, x = input.axes.moveX ?? 0, z = input.axes.moveZ ?? 0, length = clamp(Math.hypot(x, z), 1, 2);
  const speed = walk.speed / length, sin = Math.sin(yaw), cos = Math.cos(yaw);
  ctx.self.velocity.x = (x * cos - z * sin) * speed;
  ctx.self.velocity.z = (-x * sin - z * cos) * speed;
  if (input.pressed.jump && ctx.self.isGrounded) ctx.self.velocity.y = walk.jump;
}
