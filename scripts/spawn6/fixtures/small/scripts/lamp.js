import { glow } from "../mods/glow/lib/api.js";
const looks = { warm: 1, cold: 2 };
export async function onSpawn(ctx) {
  const said = JSON.parse(ctx.files.read("scripts/lib/data/lamp.json"));
  const look = await import(`./looks/${ctx.self.state.colour}.js`);
  ctx.self.state.light = glow(look.colour, said.power * looks[ctx.self.state.colour]);
}
