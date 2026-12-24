export default function (ctx) { return `<div style="position:absolute;left:16px;top:16px;color:white">${ctx.place.state.seconds ?? 0} s</div>`; }
