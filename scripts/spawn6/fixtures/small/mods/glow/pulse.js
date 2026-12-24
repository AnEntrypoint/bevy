import { glow } from "lib/api.js";
export function onInput(ctx, input) { if (input.pressed["glow:pulse"]) ctx.self.state.pulse = glow("oklch(0.9 0.1 100)", 1); }
