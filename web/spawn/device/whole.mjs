export function unfinished(drawing, making, left, pending) {
  const out = [];
  if (drawing) {
    for (const name of drawing.textures?.left ?? []) out.push("texture " + name);
    for (const path of drawing.models?.left ?? []) out.push("model " + path);
    for (const where of drawing.lost) out.push("shader " + where + " (could not be built)");
    if (drawing.building > 0) out.push(drawing.building + " shaders");
    if (drawing.standIns > 0) out.push(drawing.standIns + " parts without their shader");
    if (drawing.waiting > 0) out.push("game code");
  }
  if (making) out.push(left + " parts of the scene");
  if (pending > 0) out.push(pending + " things the game is preparing");
  return out;
}

const counted = (name, state) => (state && state.all > 0 ? name + " " + (state.all - state.left.length) + " of " + state.all : "");

export const countsOf = (drawing, left) => [counted("Textures", drawing?.textures), counted("Models", drawing?.models), drawing?.building > 0 ? "Shaders left " + drawing.building : "", left > 0 ? "Parts left " + left : ""].filter(Boolean).join(" · ");
