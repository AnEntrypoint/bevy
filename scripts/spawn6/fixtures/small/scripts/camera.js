export function update(ctx) {
  const player = ctx.world.localPlayer;
  if (!player) return;
  ctx.self.feetPosition = { x: player.feetPosition.x, y: player.feetPosition.y + 1.6, z: player.feetPosition.z };
}
