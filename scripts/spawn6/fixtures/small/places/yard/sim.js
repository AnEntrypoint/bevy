export const cadence = "1s";
export function tick(ctx) { ctx.place.state.seconds = (ctx.place.state.seconds ?? 0) + 1; }
