import { hashOf } from "../world/value.mjs";

const nameOf = (room) => (typeof room === "string" ? room : room.id ?? room.roomId ?? room.name);
const countOf = (room) => room.playerCount ?? room.players?.length ?? room.players ?? room.count ?? 0;
const mostOf = (ctx, room) => room.maxPlayers ?? ctx.game?.maxPlayers ?? ctx.game?.routing?.maxPlayers ?? Infinity;
const open = (ctx) => (ctx.rooms ?? []).filter((room) => !(ctx.rejectedRooms ?? []).includes(nameOf(room)) && countOf(room) < mostOf(ctx, room));

export function nextRoomName(rooms, exclude = []) {
  const taken = new Set([...(rooms ?? []).map(nameOf), ...exclude]);
  if (!taken.has("main")) return "main";
  for (let n = 2; ; n++) if (!taken.has(`room-${n}`)) return `room-${n}`;
}

export function mostFullWithSpace(ctx) {
  let best = null;
  for (const room of open(ctx)) if (best === null || countOf(room) > countOf(best)) best = room;
  return best === null ? null : nameOf(best);
}

export function firstOpenRoom(ctx) {
  const rooms = open(ctx), asked = ctx.requestedRoomId;
  if (asked && !(ctx.rejectedRooms ?? []).includes(asked)) {
    const there = (ctx.rooms ?? []).find((room) => nameOf(room) === asked);
    if (!there || rooms.includes(there)) return asked;
  }
  return rooms.length > 0 ? nameOf(rooms[0]) : nextRoomName(ctx.rooms, ctx.rejectedRooms);
}

export function roomFor(key) {
  const text = String(key), clean = text.toLowerCase().replace(/[^a-z0-9_-]+/g, "-").replace(/^-+|-+$/g, "");
  return clean === text && clean.length <= 64 && clean ? clean : `${clean.slice(0, 48) || "room"}-${hashOf(text).toString(36)}`;
}
