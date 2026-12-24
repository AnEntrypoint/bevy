import { desk, tell } from "./desk.mjs";
import { Texture, drawPass } from "./gpu.mjs";
import { shared, MAIN_FORMAT, DEEP_FORMAT } from "./materials.mjs";
import { stages, paint } from "./frame.mjs";
import { begin, look, send, sendLines, items, freshen, moved } from "./things.mjs";
import { light, cascades, casts } from "./light.mjs";

export const RAYS = `fn view_ray(uv: vec2f) -> vec3f { if (camera.flags.w > 0.0) { return camera.ahead.xyz; } let at = vec2f(uv.x * 2.0 - 1.0 + camera.projection[2].x, 1.0 - uv.y * 2.0 + camera.projection[2].y) / vec2f(camera.projection[0].x, camera.projection[1].y); return normalize((camera.world * vec4f(at, -1.0, 0.0)).xyz); }
fn view_metres(d: f32) -> f32 { if (camera.flags.w > 0.0) { return camera.range.x + (1.0 - d) * (camera.range.y - camera.range.x); } return camera.projection[3].z / max(d + camera.projection[2].z, 1e-7); }
fn view_point(uv: vec2f, metres: f32) -> vec3f { if (camera.flags.w > 0.0) { let at = vec2f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0) / vec2f(camera.projection[0].x, camera.projection[1].y); return camera.eye.xyz + (camera.world * vec4f(at, 0.0, 0.0)).xyz + camera.ahead.xyz * metres; } let ray = view_ray(uv); return camera.eye.xyz + ray * (metres / max(dot(ray, camera.ahead.xyz), 1e-4)); }
`;
const MOST_ROOMS = 6, AWAY_CASCADES = 2;
const rooms = new Map();
const letRoom = (room) => { for (const name of ["hdr", "depth", "behind", "deep"]) room[name]?.drop(); };
export function roomFor(wide, high) {
  const key = wide + " " + high;
  let room = rooms.get(key);
  if (room) { rooms.delete(key); rooms.set(key, room); return room; }
  if (rooms.size >= MOST_ROOMS) { const [old, its] = rooms.entries().next().value; letRoom(its); rooms.delete(old); }
  rooms.set(key, (room = { wide, high, hdr: new Texture({ wide, high, format: MAIN_FORMAT }), depth: new Texture({ wide, high, format: DEEP_FORMAT }), behind: null, deep: null }));
  return room;
}
export function dropRooms() { for (const room of rooms.values()) letRoom(room); rooms.clear(); }

const run = (name, list, view) => { for (const stage of stages) if (stage[name]) try { stage[name](list, view); } catch (error) { tell(error, "a view"); } };
function listed(views, room, many, isAway) {
  const { behind, deep } = shared, out = { views: [], shades: [], spots: [] };
  if (paint.reads && !room.behind) { const { wide, high } = room; room.behind = new Texture({ wide, high, format: MAIN_FORMAT }); room.deep = new Texture({ wide, high, format: DEEP_FORMAT }); }
  if (room.behind) { shared.behind = room.behind; shared.deep = room.deep; }
  try {
    for (let turn = 0; turn < 3; turn++) {
      const { gen } = shared;
      begin();
      out.views = views.map((view) => look(view, { isFlat: view.isFlat }));
      out.shades = cascades.slice(0, many).map((its) => look(its, { variant: "shade", isFlat: true }).shade);
      out.spots = isAway ? casts.map((one) => look(one.view, { variant: "shade" }).shade) : [];
      sendLines(); send(); freshen();
      if (shared.gen === gen) break;
    }
  } finally { shared.behind = behind; shared.deep = deep; }
  return out;
}
export function drawRoom(views, room, { isAway = false, finish }) {
  views[0].casts = isAway;
  const { engine } = desk, hasShades = shared.shades !== shared.blankShades, many = isAway ? light(views[0], views[0].place, hasShades ? AWAY_CASCADES : 0) : 0, lists = listed(views, room, many, isAway && hasShades);
  moved.main++;
  if (isAway) moved.shade++;
  if (!engine.draw_begin(false)) return false;
  lists.shades.forEach((list, k) => drawPass({ camera: cascades[k].slot, depth: { id: shared.shades.id, layer: k, clear: 1 }, items: items(list) }));
  lists.spots.forEach((list, k) => { const { view, layer, box, begins } = casts[k]; drawPass({ camera: view.slot, viewport: box ?? undefined, depth: { id: shared.shades.id, layer, clear: 1, load: !begins }, items: items(list) }); });
  views.forEach((view, k) => {
    const solid = items(lists.views[k].solid), glass = items(lists.views[k].glass);
    run("solid", solid, view);
    drawPass({ camera: view.slot, colours: [{ id: room.hdr.id, clear: paint.clear }], depth: { id: room.depth.id, clear: 0 }, items: solid });
    run("glass", glass, view);
    if (glass.length) {
      if (room.behind) { engine.draw_copy(false, room.hdr.id, room.behind.id); engine.draw_copy(false, room.depth.id, room.deep.id); }
      drawPass({ camera: view.slot, colours: [{ id: room.hdr.id, load: true }], depth: { id: room.depth.id, load: true }, items: glass });
    }
    finish(view, k, room);
  });
  engine.draw_submit();
  return true;
}
