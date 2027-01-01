# What converted games can use

Written by `node scripts/spawn/capabilities.mjs`; do not edit it by hand. What the games use was read from them with `--read <game folders>` and stands in `scripts/spawn/capabilities.used.json`. A row is one part of a reference. A name of the reference counts as there when the code that carries it over (the runtime of its generation, or for Spawn 7 also the game library, which goes with the site) names it, or when it is the browser's own; a row is tested when a test uses some of its names, which does not prove every one of them. Tested in node only means that every test found for a row is a node test of the drawing: no GPU has shown it as far as this table knows. Away on purpose is what a site cannot or need not have, with the reason beside it. A word can also stand for something else than the reference means, in a game and in the runtime. Only files a game reaches are read. The games' column counts the names of the row that a game uses and that few other rows share.

Games read: game-25 (Spawn 6), game-28 (Spawn 6), bush-doof (Spawn 6), game-68 (Spawn 7), game-70 (Spawn 7), game-71 (Spawn 7), wild-walkers (Spawn 7), game-16 (Spawn 6), wscheppity (Spawn 6).

## Spawn 7

26 parts: 26 there and tested, 0 there, tested in node only, 0 there, untested, 0 partly, 0 missing, 0 away on purpose.

### Told by the parts that made them

| Feature | Games using it | State | Witness |
|---|---|---|---|
| per: player | game-68 (1), game-70 (5), game-71 (1), wild-walkers (5) | works | web/spawn/core/core.test.mjs, together.test.mjs |
| per: [player, room], per: [player, slot] with room.slot | game-68 (13) | works | web/spawn/core/core.test.mjs, web/spawn/net/test/private.test.mjs |
| private: true | game-68 (13) | works: told to nobody; to the host only when the game has a server property | web/spawn/core/together.test.mjs, web/spawn/net/test/private.test.mjs |
| export const server = true | none | works between honest players; a changed page could still write it | web/spawn/core/core.test.mjs, together.test.mjs |
| server with local = true | none | works | web/spawn/core/together.test.mjs |
| type[] of positions, shared | none | works | web/spawn/core/core.test.mjs, together.test.mjs |
| job sql, database.sql | none | SQLite in the host's browser; another host has its own tables; sql of another game is refused | web/spawn/core/jobs.test.mjs, headless Chromium |
| job request | none | https to addresses that allow other sites, else the error "blocked"; a player's token is refused | web/spawn/core/jobs.test.mjs |
| job milestone, stat, score | game-70 (1) | kept in the player's browser with a notice; no boards between players | web/spawn/core/jobs.test.mjs |
| job check | none | passes every word unread | web/spawn/core/jobs.test.mjs |
| job prompt, forget, odds | game-68 (1) | only with a model built into the browser, else the error "lost"; no pictures or sound | web/spawn/core/jobs.test.mjs, with a stand-in model |
| job notify | none | while the page is open | web/spawn/core/jobs.test.mjs, with a stand-in |
| job rooms | none | this room only; the form of its text is a guess | web/spawn/core/jobs.test.mjs |
| job say | none | works | none of its own |
| job savi, voice, playerState | game-70 (1), wild-walkers (1) | away: the error "lost" | web/spawn/core/jobs.test.mjs (voice) |
| sell | none | away: a shop needs Spawn's server | CONVERSION.md names it |
| geometry/scatter: where() returning density, size, hue, light, rotation, mesh, y | none | works: the library's own code places and draws it, converted and run unchanged | scripts/spawn/drawn-check.cjs on a converted game with scatter |
| export const detailRange | none | works: bounds the detail that file's passes, counts, turns, tables, pictures, instances and models are asked with | web/spawn/draw/draw.test.mjs |
| hidden(at), fogged(lit, at) | none | works: the library's own WGSL; with no library that says fogged, it answers the colour unchanged | scripts/spawn/drawn-check.cjs on a converted game |
| geometry/far | none | the library's own text property, shipped when a thing or file gives it | none of its own |

### Found by the script

| Feature | Names | Games using it | State | Not there | What is owed | Witness | Owner |
|---|---|---|---|---|---|---|---|
| bodies | 62 | game-68 (11), game-70 (26), game-71 (15), wild-walkers (19) | there and tested |  |  | web/spawn/core/core.test.mjs, web/spawn/device/device.test.mjs | Memory |
| drawing | 45 | game-68 (8), game-70 (14), game-71 (12), wild-walkers (5) | there and tested |  |  | web/spawn/draw/draw.test.mjs, web/spawn/core/core.test.mjs | Drawing |
| effects | 45 | game-68 (9), game-70 (25), game-71 (13), wild-walkers (13) | there and tested |  |  | web/spawn/core/core.test.mjs, web/spawn/draw/draw.test.mjs | Drawing |
| land | 79 | game-68 (19), game-70 (34), game-71 (32), wild-walkers (25) | there and tested |  |  | web/spawn/core/core.test.mjs, web/spawn/draw/draw.test.mjs | Drawing |
| light | 52 | game-68 (4), game-70 (24), game-71 (6), wild-walkers (14) | there and tested |  |  | web/spawn/core/core.test.mjs, web/spawn/draw/draw.test.mjs | Drawing |
| minds | 12 | game-68 (4), game-70 (4), game-71 (3), wild-walkers (3) | there and tested |  |  | web/spawn/core/core.test.mjs, web/spawn/draw/draw.test.mjs | Memory |
| a spawn game | 6 | game-70 (3), game-71 (2), wild-walkers (1) | there and tested |  |  | web/spawn/core/jobs.test.mjs, web/spawn/device/adapter.test.mjs | Memory |
| files | 1 | game-68 (1) | there and tested |  |  | web/spawn/core/jobs.test.mjs | Memory |
| places | 2 | game-68 (1), game-70 (1), game-71 (1) | there and tested |  |  | web/spawn/core/jobs.test.mjs, web/spawn/core/core.test.mjs | Memory |
| properties | 12 | game-68 (3), game-70 (4), game-71 (3), wild-walkers (3) | there and tested |  |  | web/spawn/core/core.test.mjs, scripts/spawn/yaml.test.mjs | Memory |
| tools | 9 | game-68 (1), game-70 (3), game-71 (1), wild-walkers (1) | there and tested |  |  | web/spawn/core/core.test.mjs, web/spawn/device/adapter.test.mjs | Memory |
| change over time | 1 | none | there and tested |  |  | web/spawn/core/core.test.mjs | Memory |
| globals | 37 | game-68 (14), game-70 (16), game-71 (9), wild-walkers (14) | there and tested |  |  | web/spawn/core/core.test.mjs, web/spawn/device/device.test.mjs | Device |
| assets | 11 | game-70 (2), game-71 (1), wild-walkers (2) | there and tested |  |  | web/spawn/draw/draw.test.mjs, web/spawn/device/device.test.mjs | Device |
| input | 12 | game-68 (7), game-70 (8), game-71 (8), wild-walkers (6) | there and tested |  |  | web/spawn/core/core.test.mjs, web/spawn/core/together.test.mjs | Device |
| boxes | 14 | game-68 (6), game-70 (6), game-71 (5), wild-walkers (4) | there and tested |  |  | web/spawn/core/core.test.mjs, web/spawn/device/upload.test.mjs | Device |
| drawing | 78 | game-68 (20), game-70 (36), game-71 (24), wild-walkers (32) | there and tested |  |  | web/spawn/core/core.test.mjs, web/spawn/draw/draw.test.mjs | Drawing |
| modeling | 41 | game-68 (9), game-70 (19), game-71 (10), wild-walkers (18) | there and tested |  |  | web/spawn/core/core.test.mjs, web/spawn/draw/draw.test.mjs | Drawing |
| sound | 8 | game-68 (3), game-70 (4), game-71 (2), wild-walkers (4) | there and tested |  |  | web/spawn/device/device.test.mjs, web/spawn/device/sound.test.mjs | Device |
| library | 8 | game-70 (3), wild-walkers (2) | there and tested |  |  | web/spawn/draw/draw.test.mjs | Memory |
| physics | 27 | game-68 (2), game-70 (7), game-71 (6), wild-walkers (3) | there and tested |  |  | web/spawn/lib/physics/game.test.mjs, web/spawn/core/core.test.mjs | Physics |
| players | 53 | game-68 (11), game-70 (13), game-71 (9), wild-walkers (9) | there and tested |  |  | web/spawn/core/core.test.mjs, web/spawn/net/test/net.test.mjs | Rooms |
| screens | 36 | game-68 (10), game-70 (7), game-71 (3), wild-walkers (6) | there and tested |  |  | web/spawn/device/device.test.mjs, web/spawn/core/core.test.mjs | Device |
| server | 23 | game-68 (9), game-70 (8), game-71 (7), wild-walkers (5) | there and tested |  |  | web/spawn/core/core.test.mjs, web/spawn/core/jobs.test.mjs | Memory |
| sound | 13 | game-68 (2), game-70 (2), game-71 (2), wild-walkers (1) | there and tested |  |  | web/spawn/core/jobs.test.mjs, web/spawn/device/sound.test.mjs | Device |
| vehicles | 14 | game-68 (2), game-70 (5), game-71 (3), wild-walkers (3) | there and tested |  |  | web/spawn/core/core.test.mjs, web/spawn/lib/physics/game.test.mjs | Physics |

## Spawn 6

215 parts: 159 there and tested, 43 there, tested in node only, 0 there, untested, 0 partly, 0 missing, 13 away on purpose.

### Told by the parts that made them

| Feature | Games using it | State | Witness |
|---|---|---|---|
| Rows of .scene cells | game-25 (1165), bush-doof (75), game-16 (147), wscheppity (42) | read, known by file and line | scripts/spawn6/convert.test.mjs |
| Templates with overrides | none | works | scripts/spawn6/convert.test.mjs |
| Mods | game-25 (1), game-28 (1), bush-doof (2) | folded in; a mod's program files stay text | scripts/spawn6/convert.test.mjs |
| Data imported from yml and json | game-25 (5), game-28 (4), bush-doof (12), game-16 (21), wscheppity (29) | works | scripts/spawn6/convert.test.mjs |
| import() of a name made as it runs | game-16 (3) | works within the folder its text starts with; a name with no fixed start is refused by file and line | scripts/spawn6/convert.test.mjs |
| ctx.job: llm:*, jev:decide | wscheppity (4) | the model built into the browser, words only; without one the game is told "service_unavailable" | web/spawn6/world/world.test.mjs |
| ctx.sql, scripts/db.js | game-16 (13), wscheppity (3) | works; the tables are kept in the host's browser and guests ask the host | web/spawn6/world/world.test.mjs |
| Purchases (buyables, ctx.proposePurchase) | bush-doof (2), game-16 (3), wscheppity (2) | away: a purchase needs Spawn's server; the report names each use | scripts/spawn6/convert.test.mjs |
| routing.script, routing.alwaysOn, returnDoor | none | away: a site without a server has no list of rooms and runs nothing while no page is open; the report names each use | scripts/spawn6/convert.test.mjs |
| A texture script named with a query | game-25 (2), game-16 (21) | comes along; drawing it is Draw6's | scripts/spawn6/convert.test.mjs |
| ctx.job: text:check | wscheppity (2) | passes every word unread | web/spawn6/world/world.test.mjs |
| ctx.job: chat:send, the game's own jobs/<id>.js | none | works | scripts/spawn6/convert.test.mjs, web/spawn6/world/world.test.mjs |
| ctx.job: mail:send, chat:history, player:token, player:names, image:*, video:generate; ctx.notifyDm | game-25 (1), game-16 (4) | away: needs Spawn's server, the game is told that it is unavailable; the report names each use | scripts/spawn6/convert.test.mjs |

### Found by the script

| Feature | Names | Games using it | State | Not there | What is owed | Witness | Owner |
|---|---|---|---|---|---|---|---|
| Spawn game API | 5 | game-25 (2), game-28 (1), bush-doof (2), game-16 (2), wscheppity (2) | there and tested |  |  | web/spawn6/net/test/rooms.test.mjs, web/spawn6/draw/fx.test.mjs | World6 |
| Identity | 8 | bush-doof (3), wscheppity (2) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/net/test/rooms.test.mjs | World6 |
| State | 33 | game-25 (8), game-28 (5), bush-doof (9), game-16 (7), wscheppity (7) | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| Properties | 2 | none | there and tested |  |  | web/spawn6/draw/fx.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| Movement | 13 | game-25 (4), game-28 (2), bush-doof (4), game-16 (3), wscheppity (3) | there and tested |  |  | web/spawn6/physics/physics.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| Terrain | 11 | game-25 (3), bush-doof (3), game-16 (3), wscheppity (2) | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/world/world.test.mjs | World6 |
| Splines | 2 | game-25 (1), game-16 (1), wscheppity (1) | there and tested |  |  | web/spawn6/draw/fx.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| Camera | 7 | bush-doof (1) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| Selection | 3 | none | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs | Page6 |
| Player | 1 | none | there and tested |  |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| Timing | 13 | game-25 (2), game-28 (1), bush-doof (3), game-16 (2), wscheppity (1) | there and tested |  |  | web/spawn6/world/world.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| Jobs | 4 | bush-doof (1), wscheppity (1) | there and tested |  |  | web/spawn6/draw/ground.test.mjs, web/spawn6/world/world.test.mjs | World6 |
| Database | 1 | none | there and tested |  |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| Clock | 1 | none | there, tested in node only |  |  | web/spawn6/draw/air.test.mjs | World6 |
| The Changed Cursor (Sim.Js) | 1 | none | there, tested in node only |  |  | web/spawn6/draw/draw.test.mjs | World6 |
| Random | 1 | game-25 (1), game-28 (1), bush-doof (1), wscheppity (1) | there, tested in node only |  |  | web/spawn6/draw/ground.test.mjs | World6 |
| Logging | 3 | game-25 (1), bush-doof (2), game-16 (1), wscheppity (1) | there, tested in node only |  |  | web/spawn6/draw/ground.test.mjs, web/spawn6/draw/models.test.mjs | World6 |
| Events | 6 | game-25 (2), bush-doof (2), game-16 (1), wscheppity (2) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/fx.test.mjs | World6 |
| Spec Patches & Scripts | 29 | game-25 (5), game-28 (2), bush-doof (6), game-16 (6), wscheppity (6) | away on purpose | flySpeed, sprintMultiplier, verticalSpeed, disableFog | the flying camera, brushes and fog switch of the building mode: Spawn's building tool is not on a site; what a script writes to it is kept and read by nobody | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| World Queries | 4 | game-25 (3), game-28 (1), bush-doof (3), game-16 (2), wscheppity (1) | there and tested |  |  | web/spawn6/world/more.test.mjs, web/spawn6/world/world.test.mjs | World6 |
| Places | 3 | none | there, tested in node only |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/draw/ground.test.mjs | Rooms |
| Object Access | 20 | game-25 (2), bush-doof (2), game-16 (2), wscheppity (5) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| Lifecycle | 3 | game-25 (1), bush-doof (1), wscheppity (1) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/shapes.test.mjs | World6 |
| Spec Mutation (God Mode) | 1 | game-25 (1) | there and tested |  |  | web/spawn6/world/more.test.mjs | World6 |
| Control | 4 | game-25 (1), game-28 (1), bush-doof (1), game-16 (1), wscheppity (1) | there and tested |  |  | web/spawn6/net/test/rooms.test.mjs, web/spawn6/draw/fx.test.mjs | World6 |
| Trade | 1 | bush-doof (1) | there and tested |  |  | web/spawn6/world/more.test.mjs | Rooms |
| Joints | 4 | bush-doof (2), game-16 (1) | there, tested in node only |  |  | web/spawn6/draw/fx.test.mjs, web/spawn6/draw/ground.test.mjs | Physics |
| Ragdoll | 2 | none | there, tested in node only |  |  | web/spawn6/draw/fx.test.mjs, web/spawn6/draw/models.test.mjs | Physics |
| Hierarchy | 11 | game-25 (3), game-28 (1), bush-doof (4), game-16 (3), wscheppity (3) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/models.test.mjs | World6 |
| DM Hooks | 2 | game-25 (1) | there and tested |  |  | web/spawn6/world/more.test.mjs | World6 |
| Juice | 14 | game-25 (3), game-28 (3), bush-doof (6), game-16 (5), wscheppity (5) | there, tested in node only |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/draw/fx.test.mjs | World6 |
| Animation Mixer | 2 | game-25 (1), game-28 (1), bush-doof (1), game-16 (1), wscheppity (1) | there, tested in node only |  |  | web/spawn6/draw/fx.test.mjs | World6 |
| Self | 27 | game-25 (4), game-28 (4), bush-doof (4), game-16 (5), wscheppity (4) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| The Local Player (On A Camera Rig Alone) | 1 | none | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs | World6 |
| The Spine (The Same Members Every Behavior Ctx Carries) | 2 | none | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| State (The Compat Spellings Of Ctx.Self.State) | 2 | none | there and tested |  |  | web/spawn6/draw/fx.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| Properties (The Compat Spellings Of Ctx.Self.Feetposition / .Rotation) | 3 | none | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/fx.test.mjs | World6 |
| Behavior Hooks | 29 | game-25 (9), game-28 (3), bush-doof (9), game-16 (6), wscheppity (7) | away on purpose | editor, visual | the hooks editor and visual run only in Spawn's building tool, which is not on a site | web/spawn6/world/world.test.mjs, web/spawn6/physics/physics.test.mjs | World6 |
| ObjectProperties | 188 | game-25 (34), game-28 (12), bush-doof (60), game-16 (32), wscheppity (44) | away on purpose | **category**; blueprint | blueprint and category sort things in Spawn's building tool, which is not on a site | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | Draw6 |
| PrimitiveBase | 5 | wscheppity (1) | there, tested in node only |  |  | web/spawn6/draw/models.test.mjs, web/spawn6/draw/shapes.test.mjs | World6 |
| AtmosphereDef (full) | 68 | game-25 (16), game-28 (13), bush-doof (21), game-16 (17), wscheppity (15) | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/builtin/builtin.test.mjs | Draw6 |
| TerrainDef heightmap (full) | 47 | game-25 (8), game-28 (4), bush-doof (12), game-16 (7), wscheppity (9) | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| InputAxisDef | 4 | game-16 (1) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/page/input.test.mjs | World6 |
| InputActionDef | 14 | game-25 (2), bush-doof (4), game-16 (3), wscheppity (3) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/page/input.test.mjs | World6 |
| ObjectSpec | 12 | game-25 (3), game-28 (1), bush-doof (3), game-16 (1), wscheppity (3) | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| Parenting (full) | 6 | game-25 (1), bush-doof (1), game-16 (1), wscheppity (1) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| UI rules (full) | 6 | game-25 (1), game-28 (1), bush-doof (1), game-16 (1), wscheppity (1) | there and tested |  |  | web/spawn6/draw/draw.test.mjs, web/spawn6/builtin/builtin.test.mjs | Page6 |
| ActPayloads | 139 | game-25 (9), game-28 (3), bush-doof (19), game-16 (14), wscheppity (18) | there, tested in node only |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/draw/fx.test.mjs | World6 |
| AnimationFrameEvent | 3 | game-25 (1), game-28 (1), bush-doof (1), game-16 (1), wscheppity (1) | there, tested in node only |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/draw/fx.test.mjs | World6 |
| AnimationKeyframeValue | 3 | wscheppity (1) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/world/more.test.mjs | World6 |
| AssetMetadata | 20 | game-25 (3), game-28 (2), bush-doof (3), game-16 (2), wscheppity (2) | away on purpose | boundsVersion, gaitVersion, partsVersion, uploadedAt | the versions and the date are Spawn's bookkeeping | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | Draw6 |
| AssetPartEntry | 6 | wscheppity (1) | away on purpose | groundOffsetY, tris | a record in the game's files reaches ctx.world.assets as it is; a model without one gets none, because nothing measures its parts | web/spawn6/world/more.test.mjs, web/spawn6/draw/shapes.test.mjs | World6 |
| AssetSocketEntry | 6 | wscheppity (1) | away on purpose | groundOffsetY | a record in the game's files reaches ctx.world.assets as it is; a model without one gets none | web/spawn6/builtin/builtin.test.mjs, web/spawn6/world/more.test.mjs | World6 |
| AssetSprite2DEntry | 2 | game-25 (1), game-16 (1) | there, tested in node only |  |  | web/spawn6/draw/ground.test.mjs | World6 |
| AtmosphereSunState | 7 | none | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| Audience | 5 | none | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs | World6 |
| AuthoredClipFunction | 5 | none | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/fx.test.mjs | World6 |
| BehaviorHealth | 1 | bush-doof (1), wscheppity (1) | there, tested in node only |  |  | web/spawn6/draw/fx.test.mjs | World6 |
| BehaviorHookHealth | 7 | game-25 (4), game-28 (2), bush-doof (4), game-16 (4), wscheppity (3) | there, tested in node only |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/draw/fx.test.mjs | World6 |
| BespokeGeometrySpec | 21 | game-25 (3), bush-doof (6), game-16 (1), wscheppity (2) | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| BoneInfo | 14 | game-25 (1), bush-doof (2), game-16 (1), wscheppity (3) | there, tested in node only |  |  | web/spawn6/draw/models.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| CameraAttachPositionSpec | 3 | game-25 (1), bush-doof (1) | there and tested |  |  | web/spawn6/world/world.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| CameraCommon | 8 | game-25 (1), game-28 (1), bush-doof (1), game-16 (1), wscheppity (1) | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| CameraOrientationDef | 2 | game-25 (1), game-28 (1), bush-doof (1), game-16 (1), wscheppity (1) | there, tested in node only |  |  | web/spawn6/draw/fx.test.mjs | World6 |
| CameraTargetView | 1 | game-25 (1), game-28 (1), bush-doof (1), game-16 (1), wscheppity (1) | there and tested |  |  | web/spawn6/world/world.test.mjs | World6 |
| ClipPlane | 2 | bush-doof (1) | there, tested in node only |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/draw/draw.test.mjs | World6 |
| Contact | 3 | none | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| CreatorTabDef | 5 | game-25 (1), bush-doof (1), game-16 (1), wscheppity (1) | there and tested |  |  | web/spawn6/world/more.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| CrossingScopeQueryOptions | 6 | bush-doof (2), wscheppity (1) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| CubicBezierSpec | 3 | none | there and tested |  |  | web/spawn6/draw/shapes.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| CustomCameraDef | 10 | game-25 (3), game-28 (3), bush-doof (3), game-16 (4), wscheppity (3) | there and tested |  |  | web/spawn6/page/look.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| EngineConfig | 26 | game-25 (6), game-28 (5), bush-doof (8), game-16 (7), wscheppity (6) | there, tested in node only |  |  | web/spawn6/draw/fx.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| EngineInputAxes | 17 | game-25 (2), game-28 (2), bush-doof (2), game-16 (2), wscheppity (2) | there and tested |  |  | web/spawn6/physics/physics.test.mjs, web/spawn6/page/input.test.mjs | World6 |
| EnterPlaceOptions | 3 | none | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| FieldChunkGrid | 3 | none | there, tested in node only |  |  | web/spawn6/draw/ground.test.mjs | World6 |
| FieldChunkHandle | 5 | game-25 (1), bush-doof (1) | there, tested in node only |  |  | web/spawn6/draw/ground.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| FieldConfig | 1 | none | there and tested |  |  | web/spawn6/world/more.test.mjs | World6 |
| FilesAPI | 3 | bush-doof (1) | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| ForceEntrySpec | 3 | none | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| FxState | 22 | game-25 (4), game-28 (1), bush-doof (4), game-16 (3), wscheppity (2) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| GameUIDef | 1 | none | there and tested |  |  | scripts/spawn6-page-check.cjs | Page6 |
| GodModeVisualSpec | 2 | none | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/physics/physics.test.mjs | World6 |
| InputPointer | 3 | none | there and tested |  |  | scripts/spawn6-page-check.cjs | Page6 |
| InputState | 8 | game-25 (3), game-28 (2), bush-doof (4), game-16 (4), wscheppity (5) | there and tested |  |  | web/spawn6/page/input.test.mjs, web/spawn6/page/bindings.test.mjs | Page6 |
| InputsDef | 8 | game-25 (3), game-28 (3), bush-doof (4), game-16 (3), wscheppity (3) | there and tested |  |  | web/spawn6/page/bindings.test.mjs, web/spawn6/draw/air.test.mjs | Page6 |
| JobError | 7 | game-25 (1), bush-doof (1), game-16 (1), wscheppity (2) | there and tested |  |  | web/spawn6/world/more.test.mjs, web/spawn6/draw/fx.test.mjs | World6 |
| JobOptions | 7 | bush-doof (2), wscheppity (1) | there and tested |  |  | web/spawn6/world/more.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| JobResult | 4 | game-25 (1), bush-doof (1), game-16 (1), wscheppity (1) | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| JointBreakEvent | 4 | none | there and tested |  |  | web/spawn6/physics/physics.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| JointOptions | 21 | bush-doof (3), wscheppity (1) | there, tested in node only |  |  | web/spawn6/draw/draw.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| JumpCheckFloor | 2 | none | there, tested in node only |  |  | web/spawn6/draw/air.test.mjs | World6 |
| JumpCheckMover | 13 | game-25 (1), bush-doof (5), wscheppity (2) | there and tested |  |  | web/spawn6/physics/physics.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| JumpCheckResult | 19 | game-25 (2), game-28 (1), bush-doof (3), game-16 (1), wscheppity (3) | there and tested |  |  | web/spawn6/physics/physics.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| LegacyCameraDef | 6 | game-25 (1), game-28 (1), bush-doof (1), game-16 (2), wscheppity (1) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/page/look.test.mjs | World6 |
| LightSpec | 19 | game-25 (2), game-28 (2), bush-doof (5), game-16 (5), wscheppity (5) | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/builtin/builtin.test.mjs | Draw6 |
| LinePrimitiveSpec | 7 | bush-doof (1) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | Draw6 |
| NoiseEvent | 6 | none | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/fx.test.mjs | World6 |
| NotifyDmOptions | 6 | game-25 (1), bush-doof (2), game-16 (1), wscheppity (1) | away on purpose | **savi, cleetus** | no message is sent, so whom it speaks for has no meaning | web/spawn6/builtin/builtin.test.mjs, web/spawn6/net/test/rooms.test.mjs | World6 |
| ObjectAttachmentSpec | 5 | game-25 (1), bush-doof (2), wscheppity (2) | there and tested |  |  | web/spawn6/draw/models.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| ObjectQueryOptions | 9 | game-25 (1), bush-doof (1), game-16 (1), wscheppity (1) | there and tested |  |  | web/spawn6/physics/physics.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| ObjectQueryResult | 6 | none | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/physics/physics.test.mjs | World6 |
| ObjectView | 38 | game-25 (6), game-28 (4), bush-doof (9), game-16 (6), wscheppity (8) | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/world/world.test.mjs | World6 |
| OutOfBoundsEvent | 4 | game-25 (1), game-28 (1), bush-doof (1), game-16 (1), wscheppity (1) | there and tested |  |  | web/spawn6/net/test/rooms.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| OverlapOptions | 7 | wscheppity (2) | there and tested |  |  | web/spawn6/physics/physics.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| OverlapResult | 3 | none | there and tested |  |  | web/spawn6/draw/ground.test.mjs, web/spawn6/physics/physics.test.mjs | World6 |
| PlaceCreateOptions | 1 | none | there and tested |  |  | web/spawn6/world/world.test.mjs | World6 |
| PlaceDef | 32 | game-25 (4), game-28 (4), bush-doof (7), game-16 (7), wscheppity (6) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/ground.test.mjs | World6 |
| PlaceFieldHandle | 6 | game-25 (2), bush-doof (2), game-16 (2), wscheppity (2) | there, tested in node only |  |  | web/spawn6/draw/models.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| PlaceScopeHandle | 56 | game-25 (12), game-28 (7), bush-doof (18), game-16 (12), wscheppity (13) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | Rooms |
| PlaceStructureOptions | 3 | none | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/world/more.test.mjs | Rooms |
| PlayerFriend | 3 | none | there and tested |  |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| PlayerGuild | 3 | bush-doof (1) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | Rooms |
| PlayerMail | 7 | none | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/world/more.test.mjs | World6 |
| PlayerMailPerson | 2 | none | there and tested |  |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| PlayerParty | 3 | none | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/models.test.mjs | Rooms |
| PlayerProfile | 10 | bush-doof (1), game-16 (1) | there and tested |  |  | web/spawn6/net/test/rooms.test.mjs, web/spawn6/world/more.test.mjs | World6 |
| PlayerQueryResult | 26 | game-25 (3), game-28 (3), bush-doof (5), game-16 (5), wscheppity (5) | there and tested |  |  | web/spawn6/world/more.test.mjs, web/spawn6/net/test/rooms.test.mjs | World6 |
| PointsPrimitiveSpec | 5 | none | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | Draw6 |
| PositionSpec | 2 | bush-doof (1), game-16 (1), wscheppity (1) | there, tested in node only |  |  | web/spawn6/draw/ground.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| PresenceRow | 3 | none | there and tested |  |  | web/spawn6/net/test/rooms.test.mjs, web/spawn6/builtin/builtin.test.mjs | Rooms |
| PrimitiveSockets | 2 | none | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| RaycastHit | 18 | bush-doof (2), game-16 (3), wscheppity (2) | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| RaycastProbeResult | 3 | game-25 (1), bush-doof (1), game-16 (1), wscheppity (1) | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/net/test/rooms.test.mjs | World6 |
| RaycastVerdict | 7 | none | there and tested |  |  | web/spawn6/physics/physics.test.mjs, web/spawn6/draw/speed.test.mjs | World6 |
| RectangleSplineShapeSpec | 5 | none | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/shapes.test.mjs | World6 |
| RoadHedgesSpec | 5 | none | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/physics/physics.test.mjs | World6 |
| RoadLampPostsSpec | 5 | none | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/world/more.test.mjs | World6 |
| RoadMarkingsSpec | 6 | none | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| RoadRoadsideSpec | 4 | game-16 (1) | there, tested in node only |  |  | web/spawn6/draw/shapes.test.mjs | World6 |
| RoadSidewalksSpec | 4 | none | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/physics/physics.test.mjs | World6 |
| RotationSpec | 5 | game-25 (1), bush-doof (2), game-16 (2) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| RoutingDef | 4 | none | there and tested |  |  | scripts/spawn6/convert.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| SaidLine | 7 | bush-doof (2), game-16 (1), wscheppity (1) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| ScatterBounds | 10 | none | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| ScatterInstance | 10 | none | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/ground.test.mjs | World6 |
| ScriptedMaterialSpec | 46 | game-25 (4), game-28 (1), bush-doof (9), game-16 (2), wscheppity (3) | there, tested in node only |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/draw/draw.test.mjs | Draw6 |
| SerializedVoxelTemplate | 4 | bush-doof (1) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/ground.test.mjs | World6 |
| SharedPicture | 3 | none | there, tested in node only |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/draw/ground.test.mjs | World6 |
| SoundEndEvent | 3 | game-16 (1), wscheppity (2) | there and tested |  |  | web/spawn6/world/world.test.mjs, web/spawn6/draw/air.test.mjs | Page6 |
| SplineLightStripsSpec | 3 | none | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | Draw6 |
| SplineSample | 7 | wscheppity (1) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| SplineSpec | 32 | game-25 (3), game-28 (1), bush-doof (3), wscheppity (2) | there, tested in node only |  |  | web/spawn6/draw/shapes.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| Sprite2DMetaSpec | 8 | none | away on purpose | target_size | target_size does nothing in Spawn either | web/spawn6/draw/fx.test.mjs, web/spawn6/draw/air.test.mjs | Draw6 |
| SqlAPI | 7 | game-25 (2), game-16 (1), wscheppity (1) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/world/world.test.mjs | World6 |
| StandardMaterialSpec | 64 | game-25 (7), game-28 (2), bush-doof (12), game-16 (4), wscheppity (8) | there, tested in node only |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/draw/draw.test.mjs | Draw6 |
| TerrainBrush | 3 | none | there and tested |  |  | web/spawn6/draw/shapes.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| TerrainOffset | 1 | none | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs | World6 |
| TomeCameraState | 2 | none | there and tested |  |  | web/spawn6/world/more.test.mjs | World6 |
| TomeEventMeta | 11 | bush-doof (1), game-16 (2), wscheppity (3) | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| TomeEventOptions | 2 | game-25 (1), game-28 (1), bush-doof (1), game-16 (1), wscheppity (1) | there, tested in node only |  |  | web/spawn6/draw/air.test.mjs | World6 |
| TradeReceipt | 5 | bush-doof (1), wscheppity (1) | there and tested |  |  | web/spawn6/world/more.test.mjs, web/spawn6/builtin/builtin.test.mjs | Rooms |
| TraverseCheckOptions | 4 | wscheppity (1) | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/physics/physics.test.mjs | World6 |
| TraverseCheckResult | 17 | game-25 (2), game-28 (1), bush-doof (3), game-16 (1), wscheppity (3) | there and tested |  |  | web/spawn6/physics/physics.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| UIDef | 1 | none | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs | World6 |
| UnderwaterSpec | 6 | none | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| UpdateSchedule | 3 | game-25 (1), bush-doof (1), game-16 (1), wscheppity (1) | there, tested in node only |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/draw/fx.test.mjs | World6 |
| UpdateScheduleNearRule | 2 | none | there and tested |  |  | web/spawn6/draw/shapes.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| ViewAPI | 29 | game-25 (1), bush-doof (4), game-16 (2) | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/world/more.test.mjs | World6 |
| ViewCamera | 10 | bush-doof (2), wscheppity (1) | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| ViewCameraPose | 6 | none | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| VoxelCoord | 1 | none | there, tested in node only |  |  | web/spawn6/draw/air.test.mjs | World6 |
| VoxelFillOptions | 2 | none | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| VoxelMarkFillOptions | 3 | game-25 (1), game-28 (1), bush-doof (1), game-16 (1), wscheppity (1) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| VoxelMarkOutlineOptions | 3 | none | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| VoxelMarkPulseOptions | 2 | none | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| VoxelQueryHit | 2 | none | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs | World6 |
| VoxelQueryOptions | 4 | none | there and tested |  |  | web/spawn6/draw/shapes.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| VoxelRaycastHit | 7 | game-16 (1) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| VoxelRaycastOptions | 3 | none | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| WaterMaterialSpec | 29 | none | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/builtin/builtin.test.mjs | Draw6 |
| WorldBoundsDef | 1 | game-25 (1), game-28 (1), bush-doof (1), game-16 (1), wscheppity (1) | there and tested |  |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| builtin/physics | 25 | game-25 (4), bush-doof (1), game-16 (3), wscheppity (5) | there and tested |  |  | web/spawn6/physics/physics.test.mjs, web/spawn6/builtin/builtin.test.mjs | Physics |
| builtin/tween | 6 | game-25 (2), game-28 (2), bush-doof (3), game-16 (2), wscheppity (4) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/world/more.test.mjs | World6 |
| builtin/spline | 5 | none | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/world/more.test.mjs | World6 |
| builtin/math | 12 | game-25 (4), game-28 (4), bush-doof (5), game-16 (3), wscheppity (6) | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/builtin/builtin.test.mjs | World6 |
| builtin/vec3 | 16 | game-25 (1), game-28 (1), bush-doof (1), wscheppity (1) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| builtin/easing | 23 | game-25 (1), game-28 (1), bush-doof (1), game-16 (1), wscheppity (6) | there, tested in node only |  |  | web/spawn6/draw/air.test.mjs | World6 |
| builtin/nav | 6 | game-25 (1), game-16 (1), wscheppity (4) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/physics/physics.test.mjs | World6 |
| builtin/path | 9 | game-25 (1), bush-doof (2), game-16 (1), wscheppity (2) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/ground.test.mjs | World6 |
| builtin/ballistics | 4 | none | there, tested in node only |  |  | web/spawn6/draw/air.test.mjs | World6 |
| builtin/room-routing | 5 | bush-doof (1) | away on purpose | pickRoom | a site without a server has no list of open rooms to choose from; the report names routing.script by file and line | web/spawn6/draw/air.test.mjs | Rooms |
| builtin/terrain | 9 | game-25 (1), game-28 (1), bush-doof (2), game-16 (1), wscheppity (2) | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/net/test/rooms.test.mjs | World6 |
| builtin/noise | 15 | game-25 (3), game-28 (1), bush-doof (3), game-16 (1), wscheppity (2) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/ground.test.mjs | World6 |
| builtin/voxels | 24 | game-25 (6), game-28 (3), bush-doof (9), game-16 (3), wscheppity (7) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/ground.test.mjs | World6 |
| builtin/vibe | 56 | game-25 (10), game-28 (2), bush-doof (26), game-16 (11), wscheppity (17) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| builtin/fx | 132 | game-25 (31), game-28 (12), bush-doof (40), game-16 (21), wscheppity (35) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| builtin/tsl | 131 | game-25 (22), game-28 (12), bush-doof (32), game-16 (7), wscheppity (18) | there, tested in node only |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/draw/draw.test.mjs | Draw6 |
| builtin/three | 133 | game-25 (18), game-28 (6), bush-doof (23), game-16 (9), wscheppity (14) | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/builtin/builtin.test.mjs | Draw6 |
| builtin/lighting | 18 | game-25 (3), game-28 (2), bush-doof (2), game-16 (1), wscheppity (3) | there, tested in node only |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/draw/fx.test.mjs | Draw6 |
| builtin/water | 44 | game-25 (2), game-28 (1), bush-doof (5), game-16 (1), wscheppity (4) | there, tested in node only |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/draw/ground.test.mjs | Draw6 |
| builtin/env | 9 | game-25 (1), bush-doof (2), game-16 (2), wscheppity (1) | there and tested |  |  | web/spawn6/builtin/builtin.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| builtin/postfx | 55 | game-25 (11), game-28 (7), bush-doof (18), game-16 (5), wscheppity (10) | there and tested |  |  | web/spawn6/draw/air.test.mjs, web/spawn6/builtin/builtin.test.mjs | Draw6 |
| PrimitiveSpec | 34 | game-25 (6), game-28 (1), bush-doof (10), game-16 (3), wscheppity (6) | there and tested |  |  | web/spawn6/draw/shapes.test.mjs, web/spawn6/physics/physics.test.mjs | Draw6 |
| ScriptedPrimitiveSpec | 1 | none | there, tested in node only |  |  | web/spawn6/draw/draw.test.mjs | Draw6 |
| ScatterSpec | 2 | none | there and tested |  |  | web/spawn6/world/more.test.mjs, web/spawn6/draw/ground.test.mjs | World6 |
| ObjectPhysics | 4 | none | there and tested |  |  | web/spawn6/physics/physics.test.mjs | World6 |
| PlayerDef | 1 | none | away on purpose | platformState | platformState guards values of a player that only Spawn's server may write; a site has no such server |  | World6 |
| LeaderboardDef | 1 | none | there, tested in node only |  |  | web/spawn6/draw/air.test.mjs | World6 |
| AchievementDef | 2 | game-25 (1), game-28 (1), bush-doof (1), game-16 (1), wscheppity (2) | away on purpose | **trophy** | an achievement's trophy is a picture on Spawn's own page of the game | web/spawn6/world/more.test.mjs | World6 |
| BuyableDef | 5 | game-25 (1), game-28 (1), bush-doof (5), game-16 (1), wscheppity (3) | away on purpose | **imageUrl, priceSpoins, minSpoins, onPurchase** | a purchase needs Spawn's server; the report names buyables by file and line | web/spawn6/world/more.test.mjs | World6 |
| MusicAPI | 4 | game-25 (1), bush-doof (2), game-16 (2), wscheppity (2) | there and tested |  |  | web/spawn6/draw/fx.test.mjs, web/spawn6/world/more.test.mjs | Page6 |
| RaycastOptions | 5 | game-25 (2), game-28 (2), bush-doof (2), game-16 (2), wscheppity (2) | there and tested |  |  | web/spawn6/physics/physics.test.mjs, web/spawn6/draw/air.test.mjs | World6 |
| RagdollOptions | 3 | none | there and tested |  |  | web/spawn6/physics/physics.test.mjs | Physics |
| scatter | 1 | none | there, tested in node only |  |  | web/spawn6/draw/ground.test.mjs | World6 |
| BrushDef | 4 | bush-doof (1) | there and tested |  |  | web/spawn6/world/more.test.mjs | World6 |
| CustomPrimitiveSpec | 2 | game-25 (1), game-28 (1), bush-doof (1), game-16 (1), wscheppity (1) | there, tested in node only |  |  | web/spawn6/draw/ground.test.mjs, web/spawn6/draw/draw.test.mjs | Draw6 |
| GameSpec | 10 | game-25 (2), game-28 (2), bush-doof (2), game-16 (5), wscheppity (3) | away on purpose | creatorUi, voiceMood, authoredClips | nameplates: false hides the names over heads. The rest is not for a site: boards and achievements on Spawn's page, the building tool, voice, and an old form of clips | web/spawn6/world/more.test.mjs, web/spawn6/page/parts.test.mjs | Page6 |
| TerrainDef | 17 | game-25 (1), game-28 (1), bush-doof (1), wscheppity (1) | there and tested |  |  | web/spawn6/draw/ground.test.mjs, web/spawn6/world/more.test.mjs | World6 |
| TerrainRoomsCeilingDef | 1 | game-25 (1), bush-doof (1), game-16 (1), wscheppity (1) | there, tested in node only |  |  | web/spawn6/draw/shapes.test.mjs | Rooms |
| TerrainRoomsLightingDef | 1 | none | there and tested |  |  | web/spawn6/world/more.test.mjs | Draw6 |
| TerrainVoxelBlockTicksDef | 2 | none | there and tested |  |  | web/spawn6/world/more.test.mjs | World6 |
| VoxelMaterialBlockBehaviorDef | 3 | none | there and tested |  |  | web/spawn6/world/more.test.mjs | Draw6 |
| VoxelMaterialDef | 6 | bush-doof (2), game-16 (1) | there and tested |  |  | web/spawn6/draw/ground.test.mjs, web/spawn6/world/more.test.mjs | Draw6 |
| VoxelPlacementDef | 8 | bush-doof (1) | there and tested |  |  | web/spawn6/world/more.test.mjs, web/spawn6/net/test/rooms.test.mjs | World6 |
| VoxelStructureDef | 1 | none | there and tested |  |  | web/spawn6/world/more.test.mjs | World6 |
