export const parts = { Reader: "scripts/spawn6 and web/spawn6/read", World6: "web/spawn6/world", Draw6: "web/spawn6/draw", Page6: "web/spawn6/page", Physics: "web/spawn6/physics", Rooms: "web/spawn6/net" };

export const site = {
  from: "Reader",
  modules: "game/site.mjs: { id, build, name, description, settings, media, previews } as for Spawn 7; game/world.mjs: default export = the game below, the 'game' line of World",
  game: {
    generation: "6", id: "text, the same for every build of this game: the name of rooms and saves", build: "text that changes with the code", name: "text", description: "text",
    config: "world.config.yaml as data, untouched; mods are not folded in",
    places: "{ <place>: { config: places/<place>/config.yaml as data, rows: [{ id, ...spec }] in file order, template, overrides and children as written } }",
    lines: "{ '<place>/<id>': [file, line] }: where a row stands, for faults",
    templates: "{ '<file>#<export>': spec } for every template whose module is plain data at conversion; the others are found through scripts['<file>']",
    scripts: "{ '<path>': () => Promise<module> }: every script the game can reach, also those only a string names",
    load: "the same table as scripts", hooks: "{ '<path>': [export name] }", order: "[path]: scripts a row, a config or a program names, to load before the first tick",
    sims: "{ world: path or null, places: { <place>: path } }", ui: "{ world: path or null, places: { <place>: path } }", db: "scripts/db.js or null",
    mods: "{ <mod>: its mod.json, with behavior, tab.render and template paths made paths of the tree }",
    files: "[path]: every text file scripts may read; reads: [path]: those they name, to bring before the first tick; read(path) -> Promise<text or null>; fileUrl(path) -> address or null", assets: "{ 'cdn/<name>': AssetMetadata } from world.assets",
    base: "URL the game's files stand under; url(path) -> address of one script for a worker, a worklet or a frame",
    media: "(ref) -> address of a /cdn/ name on the site, or null when it is not there; media.names is the whole table, media.previews { <address>: { at, wide, high } }",
  },
};

const line = (from, args, answer, does) => ({ from, args, answer, does });

export const offers = {
  "read/shape.mjs": {
    scriptPath: line("Reader", "(ref)", "path", "scripts/x.js, /scripts/x.js and ./scripts/x.js are one script; engine/<name> stays as it is"),
    cdnName: line("Reader", "(text)", "'cdn/<name>' or null", "/cdn/x, cdn/x and an address that ends in /cdn/x are one asset"),
    templateRef: line("Reader", "(ref)", "{ path, name }", "templates/x.js#y; without #y the export default, else the only export"),
    merge: line("Reader", "(under, over)", "a new object", "maps are merged, lists and values replaced, a map of another kind replaces the one below it"),
    dressed: line("Reader", "(spec, moduleOf)", "spec without template and overrides", "moduleOf(path) answers a loaded module; a template that is not there throws with its name"),
    expand: line("Reader", "(spec, moduleOf, parent = null)", "[row], parents first", "children become rows <parent>/<id>; a child with no id gets <parent>/<index>"),
    templatesIn: line("Reader", "(spec)", "[path]", "the template files a spec needs, also those of its children and its scatter"),
  },
};


export const builtins = {
  physics: "Physics", nav: "World6", path: "World6", tween: "World6", spline: "World6", math: "World6", vec3: "World6", easing: "World6", ballistics: "World6", "room-routing": "World6", terrain: "World6", noise: "World6", env: "World6", voxels: "World6", vibe: "World6", fx: "World6",
  tsl: "Draw6", three: "Draw6", lighting: "Draw6", water: "Draw6", postfx: "Draw6",
};

export const pages = {
  "page/index.html": line("Page6", "{{title}} {{description}} {{lang}} {{cover}}", "the page", "the converter fills the four words and writes it as index.html; it loads spawn6/page/boot.mjs"),
};

export const rules = [
  "import { x } from 'builtin/<name>' in a game becomes an import of web/spawn6/builtin/<name>.mjs, a file its provider writes; the converter names file and line for a name that file does not export",
  "import data from './x.yml' or './x.json' becomes a module with the data as its default export and each key that is a name as an export",
  "a script keeps its lines and its line numbers, so the place of a fault in the site is its place in the game",
  "a script is one module for all things that wear it, as in Spawn: its top level runs once a page",
  "ctx.sleep, async hooks and import() are left as they are written",
  "the site holds web/spawn6 as spawn6/, web/spawn as spawn/, the engine as spawn/engine/, the game as game/world/",
  "the converter copies every .mjs of web/spawn6 outside test folders and *.test.mjs, and what those files import",
];

export const page = {
  ports: "ports.page = { quality(), device(), controls(surface), vibe(row), pixel(), size() -> { width, height } in CSS px, input, settings, audio }",
  running: "page/start.mjs: export let running: null, then the kit once the loop runs. kit.drawn: false until the first whole picture stands, then true; kit.frames, kit.ticks, kit.stop()",
  start: "start.mjs: start(game, { canvas, site }) -> kit. Makes the parts in this order: page = createPage(kit), world = createWorld(game, ports), draw = createDraw(kit), physics = createPhysics(kit), rooms = createRooms(kit); kit = { game, site, canvas, page, world, draw, physics, rooms, ports }, filled as they are made. ports is one object handed to createWorld and filled with { physics, rooms, draw, page } before world.load(). A part that has ready() is awaited after world.load(); then world.begin(). Each part file: page/index.mjs, draw/index.mjs, physics/index.mjs, net/index.mjs",
  loop: "start.mjs, once a drawn frame: page.frame(ms) (events to held state and look), rooms.frame?.(ms) (remote records land), as many world.step() as are due, world.frame(dt, alpha), draw.frame(dt, alpha), page.paint(ms), rooms.sent?.(ms). At most 5 ticks catch up in one frame; a hidden tab ticks from a worker timer, without draw and paint. The page gives world.input(clientId, state) before each step",
  input: "page.input.take() -> InputState with axes, held, pressed, released, pressedAt, actionData, pointer: one object, reused, made anew each tick; page.input.moved: false when nothing is held, moved or turned, then world need not wake a sleeping body",
  act: "page.input.act(name, data): what sendAction(name, data) of the HUD does: pressed[name] and held[name] for one tick with actionData[name] = data, released[name] in the next",
  labels: "page.input.labelOf('actions' | 'axes', name) -> string | null: the key's or button's word on this device; ctx.world.inputs.actions.<name>.label reads it. page.input.serial moves when labels change (a pad, a finger, a new key)",
  controls: "ports.page.controls(surface) -> { touch, locked, inputs }: surface 'touch', 'keyboard' or 'gamepad' is the one last used",
  look: "page.look.view = { yaw, pitch } radians, integrated at display rate from mouse, stick and finger with the camera row's sensitivity, minPitch and maxPitch, three.js signs (yaw 0 looks along -z, left is plus). Written to world.look before each step and each frame when camera.orientation.source is 'look'. A write to the camera's state.yaw or state.pitch by a script sets it",
  subscribed: "page takes audio, ui, camera, inputs, music, ambience, letterbox, vignette, look-free page effects and events (playSound, stopSound, preload, haptic, uiEvent, screenFlash, outlinePage, openSettings, openInvite, openShare) from world.subscribe itself; no part needs to call it for them",
  panels: "page.panels.of(row.num) -> { canvas, width, height, metres, facing, serial } | null: the drawn picture of a thing's ui field (HTML). Draw puts it on a quad metres wide, height by the canvas, both sides, unlit, blended, and uploads it again only when serial moved; facing 'player' turns the quad about up to the eye",
  audio: "page.audio.readout(row.num) -> object | undefined: what an audio program says of itself, at most 250 ms old; world answers row.audio.readout with it. page.audio.vibe(row.num) serves ports.page.vibe",
  heard: "page.audio.level (0 to 1) and page.audio.spectrum (Uint8Array(256), 20 Hz to 20 kHz, equal steps of pitch): what this player hears, for audioLevel and audioSpectrum. Draw calls page.audio.listen() once a frame while a drawn material uses them; without that call nothing is measured",
  kept: "page.kept.read() -> promise of what this browser keeps for its player ({ state } or null); page.kept.write(state) writes the local player's state, at most once a second and when the page goes. Rooms puts it in join({ state })",
  device: "page.device = { class: 'desktop' | 'tablet' | 'mobile', coarse, pixelRatio }, page.quality() -> 'low' | 'medium' | 'high': the person's choice, else by device; served as ports.page.device() and quality()",
  settings: "page.settings = { lookSensitivity, invertY, fov, reduceMotion, reduceFlashing, quality, volumes }, live; page.onSettings(fn)",
  notes: "page.say(text) loading line; page.fault({ script, line, column, message }) in the console once, never shown to the player; page.toast(text)",
};

export const pageNeeds = {
  reading: "World: world.reading(player, fn) -> { value, seen }: runs fn(ctx, player) with the read-only pageContext and notes what it read. seen.moved() -> bool: a value read in that run has changed; allocates nothing, costs the rows read. seen.clock: ctx.now() was read. The HUD and each name tag render again only when moved() says so, and at 10 Hz when seen.clock",
  uiEvent: "World: a press on a panel's element with id=\"buy\" is world.hear({ name: 'ui:buy', payload: { by: <player id> }, sourceId: <panel row id>, to: <its nearest ancestor-or-self with a behaviour> }) and is sent on by Rooms like any emit",
  soundEnd: "World: world.soundEnded(row, { soundId, clip, durationSeconds }) runs onSoundEnd; ctx.emit('playSound', …) returns the soundId it puts in the event's payload.soundId, and stopSound names it",
  me: "World: world.localPlayer() -> Row | null; world.camera() -> the live camera row's data for the local player (orientation, sensitivity, minPitch, maxPitch, pointerLock, state); world.modeOf(place)",
  sounds: "World: rows carry what the acts of sound left, so that a late joiner hears it: world row data.music = { layers: { <name>: { ref, loop, volume, fade, at } }, duck: { gain, duration, at } | null, fade }; player rows data.music, ambience, gains, letterbox, vignette. page calls world.soundPlaying(row, { soundId, clip, durationSeconds, onPlaying }) when a sound starts. Reading row.audio.readout counts as seen.clock",
  image: "Draw: draw.image('scripts/tex-….js?slot=…') -> promise of an address for an <img> in ui.js",
  fonts: "Reader: spawn6/page/fonts/*.woff2 and OFL.txt are part of the site",
  head: "World: world.headOf(row, out: Float64Array(3)) -> bool: the drawn top of a body, where its name tag stands",
  draw: "Draw: draw.project(x, y, z, out) -> bool (CSS px, px, metres in front), draw.ray(x, y, out: Float64Array(6)), draw.pick(x, y) -> { row, distance, u, v } | null for a quad of page.panels (u, v 0 to 1, v down), draw.resize() is called by the page after a change of size",
  rooms: "Rooms: rooms.clientId, rooms.invite() -> { url } | null, rooms.menu() -> Element[]; Rooms calls world.join for the local player with page.kept.read()",
  reader: "Reader: game.media(ref) -> address of a /cdn/ name or tree file on the site; game.scripts['scripts/ui.js']() resolves to the module as is, its imports of .yml data included. index.html = web/spawn6/page/index.html with {{title}}, {{description}}, {{cover}} and {{lang}} filled; it loads spawn6/page/start.mjs, which imports ../../game/site.mjs and ../../game/world.mjs",
};

export const world = {
  createWorld: "world/world.mjs: createWorld(site, ports) -> world. site: the Reader's (see site). ports: { physics, rooms, draw, page }, each may be absent; every port method below is optional",
  load: "world.load() -> promise: loads site.order and every script a config, a row or a program names; then world.begin() lays the rows of the places. A script named later loads then, and its first onSpawn waits for it",
  step: "world.step(): one tick of world.tickSeconds (engine.simulation.tickRateHz, 30). Order: ports.rooms.before, input, timers, events, tick.phase pre, update, tweens and splines, ports.physics.step(dt, place), contacts, tick.phase post, sim programs at their cadence, lifetimes, bounds, flush",
  frame: "world.frame(dt, alpha): once a drawn frame, after the ticks: runs the camera rig's update and lateUpdate on drawn poses (lateUpdate of every other row runs in step, after physics); writes world.view = { position, quaternion, fov, near, far, projection, orthoSize, orthoSqueeze, hidden, hidePlayer, faded, layers, pixelSnap, place, yaw, pitch, began }",
  ids: "row.id is the row's key on every page, unique in the whole world; row.name is what its author wrote. They differ only for a thing whose id another place used first: its key is '<place>::<id>'. Scripts see names. world.row(id) takes a key; world.named(name, place) takes a name found in a row's data (parent, target, attachTo) and answers the Row of that place. An event's to, via and its payload's id, attachTo, target and follow are keys already",
  records: "world.recordOf(row) -> { op: 'spawn', id, spec }; row.data['~born'] lists the scripts whose onSpawn has finished: a page that takes a row over runs it again for ctx.self.session only, and its writes, spawns and events are dropped",
  liquid: "world.liquidEntered(row, liquid), world.liquidLeft(row, liquid): Physics tells, onLiquidEnter and onLiquidExit hear",
  soundPlaying: "world.soundPlaying(row, { soundId, clip, durationSeconds, onPlaying }) calls onSoundPlaying; world.clipEnded(row, channel) sets anim.<channel>.finished on the page that runs the row; world.vibePattern(row)",
  players: "world.players(place) -> iterable of player Rows; world.scatterOf(row) -> the placed copies of a scatter bed; world.gliding: Set of rows drawn between ticks although no script moved them",
  desk: "events whose name begins with ~ are the world's own (a guest's ctx.sql asks the host with ~ask, ~answer comes back); ports.rooms.event carries them like any other and they reach no sink. event.from (the asker's row id, set by Rooms' host) must be the player asked for",
  said: "a player's typed line is world.contextOf(player, null).emit('say', { text, scope }); its event carries spoken: true and it reaches the speaker's own onSay, else the place's sim.js, else the world's, and the say ears. A say event without spoken is the world's line (a script's emit): draw it without a player's name; it rings nothing. ports.page.busy() -> bool answers the local player's inputHeld",
  sun: "world/sun.mjs: hourOf(atmosphere, now, seconds, tick, tickSeconds), sunWay(atmosphere, hour) -> the way toward the sun, isTurning(atmosphere): the one rule for ctx.place.atmosphere.sunState and the light Draw makes",
  clipEvent: "world.clipEvent(row, { name, animation, frame }) calls onAnimationEvent on the page that runs the row. There is no fxEnded: an effect that has played out leaves its row alone, as the reference says it ends when its owner is removed",
  portals: "world.layPlace(place) is safe on any page: its rows are laid (Rooms sends none of them). On the page that runs them their onSpawn and ears start as in any laid place, their updates only near a player",
  doors: "a thing of another place is told to scripts as world.farId(row) ('<place>::<name>'; a player keeps its id) and world.addressOf(row) ('world:<site.id> +<place>#<name>'); world.named, getObject and emit's to and via take both. A row's bare key is not enough: it can be the name of another thing in the asking place. An event through a door, or to a thing of another place, carries event.origin and reaches the ear as meta.origin = { world, actor, script, door, exit, address }",
  tables: "world.tables() -> Uint8Array | null: the file of ctx.sql on the host's page (null on a guest and until the tables are open; with scripts/db.js the first call opens them); it copies the whole file, so ask only when world.tablesVersion (a number, 0 until open) has changed. world.takeTables(bytes) -> bool: a guest holds them in memory and opens them if its page becomes the host; its own older tables go into its backups. false: this page is the host, or it is no SQLite file",
  crossings: "world.crossings = the last 256 steps through a door, oldest first: { id, entityId, actorId (the door), link, state: crossed | refused, verdict, feet, at, world }. feet = { x, y, z } in metres where the walker stood in the door's place before the step, null when the walker was in another place; a door just come through (latched) makes no entry",
  replaying: "world.replaying -> { cue, hud } | null and world.slowed -> { grade } | null: while either is there world.frame lays the recorded pose of every row that moved and the recorded view; the game itself runs on",
  social: "party, guild and mail go as events named ~party, ~guild, ~mail and ~note between the players of a room; guild, letters, milestones and stats are kept under spawn6:<name> in ports.store ?? localStorage. ports.page.ask(text, yes) is used for a party's ask and its portal when the page offers it, else ports.page.toast(text)",
  subscribe: "world.subscribe(sink) -> stop. sink(batch) at the end of each tick that changed anything. batch = { tick, now, spawned: Row[], destroyed: Row[], moved: Row[], changed: Change[], events: WorldEvent[] }; its lists are reused, copy what you keep",
  Change: "{ row, path, value, delta }: path is a dotted string from the row's root: 'material.params.hue', 'state.hp', 'anim.walk', 'parent'. value undefined: deleted. A list is one value. row.num 0 is the world row ('state.x', 'camera.fov', 'inputs…'); a place is a row too (row.kind 'place', 'atmosphere.look.params.x', 'state.x'). delta: set when the path is a merge counter and the write was a step",
  Row: "{ num, id, kind: 'object' | 'player' | 'camera' | 'place' | 'world', place, parent: Row | null, children: Row[], data (plain spec, read only), audience, local, alive }. num is stable for the row's life and indexes world.columns; it is reused only after the batch that tells of the end",
  columns: "world.columns: { feet: Float64Array 3n, turn: Float64Array 4n (x y z w), size: Float64Array 3n, velocity: Float64Array 3n, spin: Float64Array 3n (radians/s), drawnFeet: 3n, drawnTurn: 4n }, all relative to the parent but velocity and spin; remade when they grow (read them again each tick)",
  worldPose: "world.poseOf(row, out: Float64Array(7), drawn = false): feet and turn in the place's frame, parents and attachments folded in",
  rowOf: "world.row(id) -> Row | null; world.rowAt(num) -> Row | null; world.rows(place) -> iterable of Row",
  handle: "world.handle(row) -> the ObjectView or PlayerQueryResult a script gets; world.contextOf(row, script?) -> ctx; world.pageContext(player) -> the read-only ctx of ui.js, name tags, selectors and looks",
  apply: "world.apply(records): writes from outside (Rooms): { op: 'spawn', id, num?, spec } | { op: 'destroy', id } | { op: 'set', id, path, value, delta } | { op: 'pose', id, feet, turn, velocity, spin }. They wake rows and reach every sink with batch.remote true for those changes, and never go back to Rooms. A change made here to a row that another page runs carries change.foreign true",
  snapshot: "world.snapshot() -> records that make the world on another page (apply takes them); world.save() / world.restore(kept): what outlives the room: world.state, player.state by userId, rows of persistent places",
  runs: "ports.rooms.runs(row) -> bool: this page runs the row's behaviours. Absent: true. world.reassigned(row): call it when the answer changes",
  runsProgram: "ports.rooms.runsProgram(place | null) -> bool: this page runs that sim.js",
  now: "ports.rooms.now() -> room clock in ms. Absent: the page's own clock from 0 at begin",
  event: "world.hear(event): an event from another page. ports.rooms.event(event) is told of every ctx.emit that must leave the page. event = { name, payload, sourceId, placeId, to, audience, id, at }. Acts (playSound, fx, screenShake, …) also reach every sink in batch.events on each page that may see them",
  join: "world.join({ clientId, userId, displayName, isGuest, isLocal, arrival, state, at, data }) -> Row 'player/<clientId>'; world.leave(clientId)",
  input: "world.input(clientId, InputState): the frame's input, given before step; Page6 makes it, world hands it to onInput of the player, of what the player controls and of the camera rig",
  contact: "ports.physics.step answers nothing; it calls world.moved(row, x, y, z, qx, qy, qz, qw), world.spun(row, vx, vy, vz, wx, wy, wz), world.touching(row, { grounded, ceiling, wallLeft, wallRight, normal }), world.collided(a, b, contact), world.entered(a, b), world.left(a, b), world.jointBroke(row, event)",
  asked: "a velocity or a pose a script wrote is in batch-free form for physics: world.asked.velocity and world.asked.pose are Row lists filled since the last physics step; world.asked.forces the rows with live forces",
  terrain: "world.ground(place) -> { heightAt(x, z), normalAt(x, z, out), materialAt(x, z), waterAt(x, z), spacing, version }: the generator script with the marks and the edits folded in. Physics and Draw build from it",
  drawPort: "ports.draw: { bounds(row), skeleton(row), boneNames(row), morphNames(row), socket(row, name), triangles(row), worldToScreen(position), stats(), fxState(row) }",
  pagePort: "ports.page: { quality(), device(), vibe(row), controls(surface), pixel() }",
  physicsPort: "ports.physics: { step(dt, place), measure(row), sleeping(row), overlapping(row), liquid(row), raycast, overlapPoint, overlapSegment, traverseCheck, jumpCheck }",
  setLook: "world.look(yaw, pitch): Page6 hands the integrated look in radians; world.view.yaw / pitch and ctx.self.view read it",
  clipOf: "world.clipOf('script#export') -> an authored clip function. A function written into a row (an anim channel's clip) is kept as that reference, so rows are always plain data",
  faults: "world.onFault(fault => …): { script, hook, line, column, message, rowId, count }; each also goes to the console once per place in the source",
  fxProgram: "builtin/fx.mjs: readProgram(text) -> the same data builtin/fx's fx(...) answers, for 'fx\\npop …' strings; faults name the line. Draw6 compiles that data",
  reading: "world.reading(player, fn, seen?) -> { value, seen }: runs fn(ctx) with the read-only page ctx and records what it read; seen.moved() is true once one of those paths has changed, seen.clock is true when fn read ctx.now() or a pose. Pass seen again to reuse it",
  localPlayer: "world.localPlayer() -> Row | null; world.camera() -> the camera rig's Row; world.modeOf(place) -> '3d' | '2d-side' | '2d-top' | 'ui'; world.headOf(row, out: Float64Array(3)) -> the top of the thing in its place's frame",
  soundEnded: "world.soundEnded(row, { soundId, clip, reason }) calls onSoundEnd. ctx.emit('playSound') answers a soundId and carries it as payload.soundId",
  wake: "a script that sleeps is woken by input only while ports.page.input.moved is not false (absent: every input wakes it)",
};


export const rooms = {
  createRooms: "net/index.mjs: createRooms(kit) -> rooms, handed on as ports.rooms. One player runs the room (the host); its page stands in for Spawn's server. No server, no STUN or TURN",
  ready: "rooms.ready() -> promise: opens the kept room and the wire; an invited page waits here for the host's world, at most 8 s when nobody answers and 15 s in all. Awaited before world.begin(). Then the first rooms.frame applies the kept or heard world and joins the local player",
  beat: "rooms.frame(ms) ahead of the ticks and rooms.sent(ms) after them, also in the ticks of a hidden tab; rooms.hidden(bool), rooms.leave() on pagehide",
  keys: "a row is named on the wire by its id; the world row is '@world', a place row '@place/<name>'. world.apply takes the same names",
  newId: "rooms.newId() -> text no other page makes: for ids of rows, timers and events made here",
  runs: "rooms.runs(row) -> bool: a row with audience 'local' and the camera: every page its own; a player's body, what names it as its controller, and what hangs from either: that player's page; what rooms.claim took: its holder; all else: the host",
  runsProgram: "rooms.runsProgram(place | null) -> bool: the host",
  simulatedBy: "rooms.simulatedBy(row) -> clientId of the player whose page runs it, 'server' when the host runs it for the room",
  claim: "rooms.claim(row): Physics calls it when the local player's body or a thing this page runs pushes a dynamic body run elsewhere. This page then runs it until it has rested 0.75 s. The host settles two claims",
  now: "rooms.now() -> ms since 1970, one clock for the room",
  event: "rooms.event(event): to: goes to the page that runs that row; audience player: to that page; else to every page, which judges place and nearness itself",
  numbers: "a write of a number over a number by a page that does not run the row travels as a step (change.delta), so two hits at once both land; every other write travels as its value and the last at the host stands",
  tables: "the host sends world.tables() packed to the next host in line (session.heir), in pieces beside the rest, at most every 5 s and 20 KB/s; that page gives them to world.takeTables. What was written after the last sending is lost if the host vanishes",
  stats: "rooms.stats() -> { netInBytes, netOutBytes, netInMessages, netOutMessages } over the last whole second, the same object each time",
  from: "event.from of an event from another page is the row id of its sender's player, set by the host",
  kept: "the host's world.save() is kept in its browser per room and build; a player's state by page.kept, under this browser's player and not under the room; where a body stood, per room",
  me: "rooms.clientId, rooms.userId (both the same after a reload in this browser), rooms.isHost, rooms.id (getRoomId), rooms.latencyMs, rooms.invite() -> { url } | null, rooms.menu() -> Element[], rooms.slot (0 for the first tab of a browser, null when no seat could be had: page.kept is kept per slot), rooms.people() -> clientIds of those here, rooms.state() -> facts for checks",
};

export const roomsNeeds = {
  names: "World: world.apply and world.row take '@world' and '@place/<name>' as id, and apply reads a record only during the call, so its lists may be reused",
  step: "World: change.delta is also set when a page that does not run the row writes a number over a number (value less the value before). Rooms adds the steps up itself, so apply is only given values",
  remote: "World: what apply does comes to the sinks in batches of their own with batch.remote true, never mixed with this page's writes",
  reset: "World: { op: 'reset' } as the first record: back to the rows the files lay, but the local player's body, local rows and the camera stay. world.snapshot() is what differs from the files: spawned rows with their data as it is now, destroyed file rows, changed paths, world and place state, pending timers",
  again: "World: a page that takes a row over runs its onSpawn for ears and session, without its writes, spawns, events and timers (path '~born' says it has run)",
  clock: "World: world.lots, lot.clock and lot.pace of each place; Rooms sets lot.clock on guests to the host's. world.flush() sends what is gathered; row.laid is true for a row from the files",
  timers: "World: ctx.after of a shared row is kept in its data (path '~timers.<id>') so that the next host fires it",
  join: "World: world.join for every player here on every page, isLocal only for its own; onArrive and onLeave run where rooms.isHost. arrival, state and at { place, feet, turn } or null are given for the local one; its page sends its data as a 'spawn' record for a row that is there, which replaces the data",
  reassigned: "World: world.reassigned(null) judges all rows anew after a change of host",
  ids: "World: ids made at run time come from ports.rooms.newId()",
};

export const draw = {
  createDraw: "draw/index.mjs: createDraw(kit) -> draw. Reads kit.world, kit.site, kit.page; serves ports.draw. The bevy engine (web/spawn/engine/spawn.js) draws; three.js in web/vendor/three is geometry library and TSL compiler only and never owns a device",
  ready: "draw.ready() -> promise: the engine runs on kit.canvas, the terrain near the camera, the first materials and the sky are drawn once. draw.progress -> { done, of }: work left before the first whole picture",
  frame: "draw.frame(dt, alpha): once a drawn frame, after world.frame. Reads world.view, world.columns.drawnFeet and drawnTurn; learns of rows only from world.subscribe",
  resize: "draw.resize(): the canvas has another size or pixel ratio",
  project: "draw.project(x, y, z, out: Float64Array(3)) -> bool: CSS px, CSS px, metres in front of the camera; false behind it",
  ray: "draw.ray(x, y, out: Float64Array(6)): CSS px to origin and unit direction in the place",
  pick: "draw.pick(x, y) -> { row, distance, u, v } | null: the nearest quad of page.panels under a CSS point, u and v 0 to 1, v down",
  bounds: "draw.bounds(row) -> { min: [x, y, z], max: [x, y, z] } | null: the drawn thing's own box in its own frame before its scale; null while its model loads",
  triangles: "draw.triangles(row) -> { positions: Float32Array, indices: Uint32Array, version } | null: what is drawn at the finest level, own frame, before scale; a skin in its rest pose",
  skeleton: "draw.skeleton(row) -> { bones: [{ name, parent, feet, turn }] } | null; draw.boneNames(row), draw.morphNames(row) -> [text]; draw.clipNames(row) -> [text]",
  socket: "draw.socket(row, bone, out: Float64Array(7)) -> bool: a bone's or socket's drawn pose in the place's frame; world uses it for things attached to a bone",
  clipLength: "draw.clipLength(row, name) -> seconds | null",
  gaitOf: "draw.gaitOf(model, refs?) -> { <clip name or address>: metres a second at scale 1 } | null while the file is not read: ctx.world.assets[model].gait. model as the row writes it; refs: clip addresses the row's anim names or a script asks for (they are measured on this body's skeleton once they are read). Walk, Run and Sprint are always looked for, in the file and then in the library; a clip that does not step has no entry. The same object a model, filled as clips come; every measure is made once. It needs the bytes only, no picture, so a hidden page answers too. draw calls world.gaitKnown?.(model, gait) for every pace it learns",
  gaitIn: "draw/models.mjs: gaitIn(bytes) -> Promise<gait> for a process that never makes a draw part",
  soundsThrough: "draw.soundsThrough(fn({ row, place, share, at, exit })): once a frame, each open door whose far place is heard: its sounds at `at`, loudness from |source - exit| + |door - ear|, times share",
  model: "draw.onModel(fn(row)) -> stop: a row's model, bones and box are there now",
  worldToScreen: "draw.worldToScreen([x, y, z]) -> { x, y, visible }: 0 to 1 across the canvas, y down",
  stats: "draw.stats() -> { fps, drawCalls, triangles, instances, gpuMs, gpuMemoryMB, programs, pending }: one object, reused",
  fxState: "draw.fxState(row) -> { alive, playing } | null",
  picture: "draw.picture() -> promise of an ImageBitmap of the next whole frame, for photos and covers",
  shapes: "draw/shapes.mjs: shapeOf(primitive, params) -> { positions, normals, uvs, indices, box }: the triangles of every primitive kind, pure and usable without the engine (Physics, tests)",
  scripted: "draw/scripted.mjs: buildGeometry(module, name, { params, random, lod, quality, device, instances }) -> the same shape as shapeOf with colours, parts and bones: what a geometry script (export geometry) draws, pure and usable without the engine",
  image: "draw.image('scripts/tex-foo.js?slot=map') -> promise of an address for an <img>: the picture a texture script paints",
  panelChanged: "draw.panelChanged(row): the page calls it when page.panels.of(row.num) has a new serial",
  posed: "draw.posed(row, out?) -> { positions, indices, boneAt(face) -> the name of the bone with the most weight on that triangle, or null } | null; draw.triangles(row, { source: true }) -> the model file's triangles without layout.box; draw/scripted.mjs contextOf(module, name, { params, seed })",
  dies: "draw.end(): lets go of the device and of its listeners",
};

export const drawNeeds = {
  site: "Reader: site.media(name) as site.media table; site.load[path]() for geometry, material, texture, look, lighting and effect scripts, each a module with its export (geometry, material, texture, look, lighting, effect)",
  ground: "World: world.ground(place) with heightAt(x, z), materialAt(x, z) -> weights by name, waterAt, spacing, size, version, and changed: [{ minX, minZ, maxX, maxZ }] since the last version, so that one dug hole builds one tile",
  tiles: "World: a tilemap ground: ground.tiles (after ground.ready()) with wide (cells a chunk is wide), size, chunk(cx, cy) -> Int32Array of tile ids (0 empty, x fastest), corner(x, y, out?) -> the world point of a cell's first corner, version, and changed: chunk keys '<cx>,<cy>', null = all. tileset, tilesetColumns, tilesetFrames, tilesetFps and material stand in place.data.terrain; ids are 1-based atlas cells. solids(cx, cy) -> [{ min, max }] merged boxes of the solid cells, flat across the axis the place mode does not use: Physics makes them as deep as it needs. A 3d-rooms ground is laid by World as ordinary boxes and lights, nothing to do there",
  slices: "World: in a 2d-side or 2d-top place a voxel ground answers every depth with the cells of terrain.defaultSlices, for solid, get and chunk alike",
  easing: "World: columns.drawnFeet and drawnTurn already follow interpolation.teleportThreshold and interpolation null; while world.replaying or world.slowed is not null they hold the recorded pose. world.slowed = { grade }: the picture runs slow, grade true wants the desaturated grade",
  view: "World: world.view as written by world.frame, with place",
  clip: "World: anim channels stay plain rows (anim.<name> = { clip, weight, speed, time, … }); draw samples them and calls world.clipOf for authored clips",
};

export const physics = {
  createPhysics: "physics/index.mjs: createPhysics(kit) -> physics, handed on as ports.physics. The solving is Rust in the engine wasm (crates/spawn/src/physics, avian and parry); the module works without a canvas, so that node tests can run it on a built engine",
  ready: "physics.ready() -> promise: the engine wasm is there (shared with draw through web/spawn/core/engine.mjs) and the colliders of the rows near a player are laid; hulls of models that still load stand as their box until draw.onModel tells of them",
  step: "physics.step(dt, place): once a tick a place, between tick.phase pre and post. Reads world.asked and what world.subscribe told since the last step, never all rows. Allocates nothing for bodies that rest",
  pose: "world.moved is given the pose of the feet in the frame of the PLACE; the world turns it into the parent's frame. velocity and spin are of the place too (spin in radians/s), but the velocity of a character with physics.up is in its own frame, as its script writes it",
  collided: "world.collided(a, b, contact): once for a pair and tick, contact = { position: [x, y, z], normal: [x, y, z], impulse }, the normal pointing out of b at a; the world gives b the same contact with the normal turned round. b is null and contact.terrain true for the ground. All objects handed over are reused: copy what you keep",
  touching: "world.touching(row, t): only when it changed: { grounded, ceiling, wallLeft, wallRight, normal: [x, y, z] | null, on: Row | null }; on is the row a body stands on",
  entered: "world.entered(trigger, other) and world.left(trigger, other): also when either goes or its collider does; world.liquidEntered(row, liquid) and world.liquidLeft(row, liquid) for onLiquidEnter and onLiquidExit",
  jointBroke: "world.jointBroke(row, { jointId, type, cause: 'force' | 'torque' | 'bodyGone', force, torque })",
  asked: "World: a row stands in world.asked.velocity when a script wrote velocity or angularVelocity and in asked.pose when position or rotation was written; Physics empties the lists at the end of its step. A dynamic body that a script moves keeps its speed; a kinematic one gets its speed from the way it was moved",
  tiles: "World: ground.tiles.solids(cx, cy) of a tilemap ground, see drawNeeds.tiles; tiles.changed names the chunks to build anew",
  forces: "World: forces.<key> stays plain data of the row and the row stands in asked.forces while it has one; impulse, settle and wake reach Physics as acts through physics.act(name, payload, row) in the tick they were given, before the step",
  act: "physics.act(name, payload, row) -> bool: 'impulse' { target, impulse, position?, angularImpulse? }; true when Physics took it",
  measure: "physics.measure(row) -> { volume, mass, centerOfMass, inertia } | null; physics.sleeping(row) -> bool; physics.overlapping(row) -> [Row]; physics.liquid(row) -> { in, level, id } | null",
  queries: "physics.raycast(place, origin, direction, options, self), overlapPoint(place, point, options, self), overlapSegment(place, from, to, options, self), traverseCheck(place, from, to, options, self), jumpCheck(place, from, to, options, self): answers as builtin/physics gives them, self the asking Row or null. A ray goes on through doors (rows whose material.view.link, or as a trigger state.link, is an address of a place), options.through deep (1; 0 stops at the first; none for a camera): a hit behind one has id world.farId(row), distance along the whole way, position and normal as if the way were straight, far { position, normal } in that place, world, address, doors [{ id, link, world, exit }]; a door that ends it is a hit with door { link, verdict: unheld | no-exit | through-spent, message }. Every hit carries objectId, one beyond a door also durableId. visuals: true also meets what is drawn without a body; the verdict of a ray at what is drawn names in pendingGeometry the ids not drawn yet; a box standing in for them says approximate: true. bodies: static | dynamic | standing (static and moved by hand, what jumpCheck and traverseCheck ask for). jumpCheck answers mover { id, side, period, periodFit, sampledSeconds, share, windows, closest } for a floor that moves",
  builtin: "builtin/physics.mjs: raycast, overlapPoint, overlapSegment, traverseCheck, jumpCheck, getInputRay, createWorld, each with ctx (ctx.world6, ctx.row) or a world of createWorld first",
  ragdoll: "physics.ragdoll(row) -> { bones: [{ name, feet: [x, y, z], turn: [x, y, z, w] }], blend, settled, serial } | null, in the frame of the place, for Draw to lay on the skeleton; one object a row, reused",
  layers: "world.config passThrough and layers.passThrough of a row are read here; a pair that passes makes no contact and no trigger",
  drop: "physics.drop(place): a place nobody is in any more; its bodies are laid anew when somebody comes",
  end: "physics.end()",
};

export const physicsNeeds = {
  geometryContext: "Draw: draw/scripted.mjs: contextOf(module, name, { params, seed }) -> the ctx a geometry script and its collider(ctx) export are called with (params with their defaults, random, noise, forward), so that both see the same numbers",
  model: "Draw: draw.bounds(row) and draw.triangles(row) are asked once a model, in draw.onModel(fn(row)) or when a row comes whose model is there; draw.triangles takes { source: true } for the triangles of the model file without layout.box",
  posed: "Draw: draw.posed(row, out?) -> { positions: Float32Array, indices } | null: the skin as it is drawn now, own frame, only for raycast with hits: 'geometry'",
  world: "World: world.liquidEntered(row, liquid), world.liquidLeft(row, liquid); world.config -> world.config.yaml as data",
  near: "World: world.players(place) -> iterable of player Rows; bodies farther than 500 m from every player are not stepped",
  rooms: "Rooms: runs(row) is asked when a row comes and at world.reassigned; a dynamic row run elsewhere is a kinematic follower here, moved by op 'pose'",
};
