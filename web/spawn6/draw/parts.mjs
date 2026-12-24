import { stages } from "./frame.mjs";
import { post } from "./post.mjs";
import * as bodies from "./bodies.mjs";
import * as models from "./models.mjs";
import * as sky from "./sky.mjs";
import * as ground from "./ground.mjs";
import * as scatter from "./scatter.mjs";
import * as water from "./water.mjs";
import * as fx from "./fx.mjs";
import * as sprites from "./sprites.mjs";
import * as lines from "./lines.mjs";
import * as panels from "./panels.mjs";
import * as acts from "./acts.mjs";
import * as views from "./views.mjs";

export async function install(kit) {
  for (const part of [sky, bodies, models, ground, water, scatter, lines, sprites, fx, panels, acts, views]) { const stage = await part.install(kit); if (stage) stages.push(stage); }
  stages.push(post);
}
