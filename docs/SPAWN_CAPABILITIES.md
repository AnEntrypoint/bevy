# What converted games can use

Written by `node scripts/spawn/capabilities.mjs <game folders>`; do not edit it by hand. A row is one part of a reference. A name of the reference counts as there when the code that carries it over (the runtime of its generation, or for Spawn 7 also the game library, which goes with the site) names it; a row is tested when a test uses some of its names, which does not prove every one of them. Only files a game reaches are read. The games' column counts the names of the row that a game uses and that few other rows share.

Games read: game-25 (Spawn 6), game-28 (Spawn 6), bush-doof (Spawn 6), game-68 (Spawn 7), game-70 (Spawn 7), game-71 (Spawn 7), wild-walkers (Spawn 7), chess-scorecard (Spawn 7), i-scrabble (Spawn 7), game-16 (Spawn 6).

## Spawn 7

26 parts: 22 there and tested, 0 there, untested, 4 partly, 0 missing.

### Told by the parts that made them

| Feature | Games using it | State | Witness |
|---|---|---|---|
| per: player | game-68 (1), game-70 (2), game-71 (1), wild-walkers (4), chess-scorecard (1), i-scrabble (1) | works | web/spawn/core/core.test.mjs, together.test.mjs |
| per: [player, room], per: [player, slot] with room.slot | game-68 (13) | works | web/spawn/core/core.test.mjs, web/spawn/net/test/private.test.mjs |
| private: true | game-68 (13) | works: told to nobody; to the host only when the game has a server property | web/spawn/core/together.test.mjs, web/spawn/net/test/private.test.mjs |
| export const server = true | chess-scorecard (1), i-scrabble (5) | works between honest players; a changed page could still write it | web/spawn/core/core.test.mjs, together.test.mjs |
| server with local = true | i-scrabble (2) | works | web/spawn/core/together.test.mjs |
| type[] of positions, shared | none | works | web/spawn/core/core.test.mjs, together.test.mjs |
| job sql, database.sql | none | SQLite in the host's browser; another host has its own tables; sql of another game is refused | web/spawn/core/jobs.test.mjs, headless Chromium |
| job request | none | https to addresses that allow other sites, else the error "blocked"; a player's token is refused | web/spawn/core/jobs.test.mjs |
| job milestone, stat, score | chess-scorecard (1), i-scrabble (2) | kept in the player's browser with a notice; no boards between players | web/spawn/core/jobs.test.mjs |
| job check | none | passes every word unread | web/spawn/core/jobs.test.mjs |
| job prompt, forget, odds | game-68 (1), i-scrabble (1) | only with a model built into the browser, else the error "lost"; no pictures or sound | web/spawn/core/jobs.test.mjs, with a stand-in model |
| job notify | none | while the page is open | web/spawn/core/jobs.test.mjs, with a stand-in |
| job rooms | none | this room only; the form of its text is a guess | web/spawn/core/jobs.test.mjs |
| job say | none | works | none of its own |
| job savi, voice, playerState | none | away: the error "lost" | web/spawn/core/jobs.test.mjs (voice) |
| sell | chess-scorecard (1), i-scrabble (1) | away: a shop needs Spawn's server | CONVERSION.md names it |

### Found by the script

| Feature | Names | Games using it | State | Not there | Witness | Part |
|---|---|---|---|---|---|---|
| bodies | 62 | game-68 (11), game-70 (27), game-71 (15), wild-walkers (19), chess-scorecard (6), i-scrabble (11) | there and tested |  | web/spawn/core/core.test.mjs, web/spawn/device/device.test.mjs | Memory |
| drawing | 45 | game-68 (8), game-70 (14), game-71 (12), wild-walkers (5), chess-scorecard (2), i-scrabble (4) | there and tested |  | web/spawn/draw/draw.test.mjs, web/spawn/core/core.test.mjs | Drawing |
| effects | 45 | game-68 (9), game-70 (25), game-71 (13), wild-walkers (12), chess-scorecard (5), i-scrabble (9) | there and tested |  | web/spawn/core/core.test.mjs, web/spawn/draw/draw.test.mjs | Drawing |
| land | 79 | game-68 (19), game-70 (34), game-71 (32), wild-walkers (25), chess-scorecard (12), i-scrabble (12) | there and tested |  | web/spawn/core/core.test.mjs, web/spawn/lib/physics/game.test.mjs | Drawing |
| light | 52 | game-68 (4), game-70 (24), game-71 (6), wild-walkers (14), i-scrabble (2) | there and tested |  | web/spawn/core/core.test.mjs, web/spawn/lib/physics/game.test.mjs | Drawing |
| minds | 12 | game-68 (4), game-70 (4), game-71 (3), wild-walkers (3), chess-scorecard (5), i-scrabble (4) | there and tested |  | web/spawn/core/core.test.mjs, web/spawn/draw/draw.test.mjs | Memory |
| a spawn game | 6 | game-70 (3), game-71 (2), wild-walkers (1), chess-scorecard (1), i-scrabble (1) | there and tested |  | web/spawn/core/jobs.test.mjs, web/spawn/device/worker.test.mjs | Memory |
| files | 2 | game-68 (1) | partly | lib/name | web/spawn/core/jobs.test.mjs | Memory |
| places | 2 | game-68 (1), game-70 (1), game-71 (1), chess-scorecard (1), i-scrabble (1) | there and tested |  | web/spawn/draw/draw.test.mjs, web/spawn/core/core.test.mjs | Memory |
| properties | 12 | game-68 (3), game-70 (4), game-71 (3), wild-walkers (3), chess-scorecard (3), i-scrabble (3) | there and tested |  | web/spawn/core/core.test.mjs, scripts/spawn/yaml.test.mjs | Memory |
| tools | 9 | game-68 (1), game-70 (3), game-71 (1), wild-walkers (1), chess-scorecard (3), i-scrabble (2) | there and tested |  | web/spawn/core/core.test.mjs, web/spawn/net/test/net.test.mjs | Memory |
| change over time | 1 | none | there and tested |  | web/spawn/core/core.test.mjs | Memory |
| globals | 37 | game-68 (14), game-70 (14), game-71 (9), wild-walkers (14), chess-scorecard (10), i-scrabble (13) | there and tested |  | web/spawn/core/core.test.mjs, web/spawn/device/device.test.mjs | Device |
| assets | 11 | game-70 (2), game-71 (1), wild-walkers (2) | there and tested |  | web/spawn/draw/draw.test.mjs, web/spawn/core/core.test.mjs | Device |
| input | 12 | game-68 (8), game-70 (9), game-71 (9), wild-walkers (7), chess-scorecard (6), i-scrabble (7) | there and tested |  | web/spawn/core/core.test.mjs, web/spawn/core/together.test.mjs | Device |
| boxes | 14 | game-68 (6), game-70 (5), game-71 (5), wild-walkers (4), chess-scorecard (3), i-scrabble (6) | there and tested |  | web/spawn/core/core.test.mjs, web/spawn/net/test/keep.test.mjs | Device |
| drawing | 82 | game-68 (21), game-70 (37), game-71 (25), wild-walkers (32), chess-scorecard (7), i-scrabble (9) | partly | property_field, property_field_x, name_count, name_k | web/spawn/core/core.test.mjs, web/spawn/draw/draw.test.mjs | Drawing |
| modeling | 41 | game-68 (9), game-70 (19), game-71 (10), wild-walkers (18), chess-scorecard (4), i-scrabble (3) | there and tested |  | web/spawn/core/core.test.mjs, web/spawn/draw/draw.test.mjs | Drawing |
| sound | 8 | game-68 (3), game-70 (4), game-71 (2), wild-walkers (4), chess-scorecard (3), i-scrabble (3) | there and tested |  | web/spawn/device/device.test.mjs, web/spawn/net/test/net.test.mjs | Device |
| library | 8 | game-70 (3), wild-walkers (2) | there and tested |  | web/spawn/draw/draw.test.mjs | Memory |
| physics | 27 | game-68 (2), game-70 (7), game-71 (6), wild-walkers (3), chess-scorecard (1), i-scrabble (2) | there and tested |  | web/spawn/lib/physics/game.test.mjs, web/spawn/core/core.test.mjs | Physics |
| players | 53 | game-68 (11), game-70 (13), game-71 (9), wild-walkers (7), chess-scorecard (10), i-scrabble (11) | partly | talking, ImageCapture, grabFrame | web/spawn/core/core.test.mjs, web/spawn/net/test/net.test.mjs | Rooms |
| screens | 36 | game-68 (10), game-70 (7), game-71 (3), wild-walkers (6), chess-scorecard (7), i-scrabble (5) | partly | **ttf**; canShare, download | web/spawn/core/core.test.mjs, web/spawn/device/device.test.mjs | Device |
| server | 23 | game-68 (9), game-70 (8), game-71 (7), wild-walkers (5), chess-scorecard (5), i-scrabble (8) | there and tested |  | web/spawn/core/core.test.mjs, web/spawn/core/jobs.test.mjs | Memory |
| sound | 13 | game-68 (2), game-70 (2), game-71 (2), wild-walkers (1), i-scrabble (1) | there and tested |  | web/spawn/core/jobs.test.mjs, web/spawn/device/device.test.mjs | Device |
| vehicles | 14 | game-68 (2), game-70 (5), game-71 (3), wild-walkers (3), chess-scorecard (1), i-scrabble (2) | there and tested |  | web/spawn/core/core.test.mjs, web/spawn/lib/physics/game.test.mjs | Physics |

## Spawn 6

196 parts: 97 there and tested, 22 there, untested, 72 partly, 5 missing.

### Told by the parts that made them

| Feature | Games using it | State | Witness |
|---|---|---|---|
| Rows of .scene cells | game-25 (1165), bush-doof (75), game-16 (147) | read, known by file and line | scripts/spawn6/convert.test.mjs |
| Templates with overrides | none | works | scripts/spawn6/convert.test.mjs |
| Mods | game-25 (1), game-28 (1), bush-doof (2) | folded in; a mod's program files stay text | scripts/spawn6/convert.test.mjs |
| Data imported from yml and json | game-25 (5), game-28 (4), bush-doof (12), game-16 (21) | works | scripts/spawn6/convert.test.mjs |
| import() of a name made as it runs | game-16 (3) | works within the folder its text starts with; a name with no fixed start is refused by file and line | scripts/spawn6/convert.test.mjs |

### Found by the script

| Feature | Names | Games using it | State | Not there | Witness | Part |
|---|---|---|---|---|---|---|
| Spawn game API | 7 | game-25 (2), game-28 (1), bush-doof (2), game-16 (2) | partly | startedAt, elapsedSeconds | scripts/spawn6/convert.test.mjs, web/spawn6/net/test/rooms.test.mjs | World6 |
| Identity | 8 | bush-doof (3) | there and tested |  | web/spawn6/net/test/rooms.test.mjs, scripts/spawn6/convert.test.mjs | World6 |
| State | 33 | game-25 (8), game-28 (5), bush-doof (9), game-16 (7) | there and tested |  | web/spawn6/net/test/rooms.test.mjs, scripts/spawn6/convert.test.mjs | World6 |
| Properties | 2 | none | there and tested |  | scripts/spawn6/convert.test.mjs | World6 |
| Movement | 13 | game-25 (4), game-28 (2), bush-doof (4), game-16 (3) | there and tested |  | scripts/spawn6/convert.test.mjs, web/spawn6/net/test/table.mjs | World6 |
| Terrain | 11 | game-25 (3), bush-doof (3), game-16 (3) | there and tested |  | web/spawn6/net/test/table.mjs, web/spawn6/page/parts.test.mjs | World6 |
| Splines | 2 | game-25 (1), game-16 (1) | there and tested |  | scripts/spawn6/convert.test.mjs | World6 |
| Camera | 7 | bush-doof (1) | there and tested |  | web/spawn6/net/test/rooms.test.mjs, web/spawn6/page/look.test.mjs | World6 |
| Selection | 3 | none | there and tested |  | web/spawn6/net/test/rooms.test.mjs | Page6 |
| Player | 1 | none | there and tested |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| Timing | 13 | game-25 (2), game-28 (1), bush-doof (3), game-16 (2) | there and tested |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| Jobs | 4 | bush-doof (1) | there and tested |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| Database | 1 | none | there, untested |  |  | World6 |
| Clock | 1 | none | there and tested |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| The Changed Cursor (Sim.Js) | 1 | none | there and tested |  | web/spawn6/net/test/table.mjs | World6 |
| Random | 1 | game-25 (1), game-28 (1), bush-doof (1) | there, untested |  |  | World6 |
| Logging | 3 | game-25 (1), bush-doof (2), game-16 (1) | there and tested |  | web/spawn6/net/test/rooms.test.mjs, web/spawn6/net/test/table.mjs | World6 |
| Events | 6 | game-25 (2), bush-doof (2), game-16 (1) | there and tested |  | web/spawn6/net/test/rooms.test.mjs, web/spawn6/net/test/table.mjs | World6 |
| Spec Patches & Scripts | 30 | game-25 (6), game-28 (2), bush-doof (6), game-16 (6) | partly | **leaf, lobby, brushes**; flySpeed, sprintMultiplier, verticalSpeed, disableFog | web/spawn6/net/test/rooms.test.mjs, scripts/spawn6/convert.test.mjs | World6 |
| World Queries | 4 | game-25 (3), game-28 (1), bush-doof (3), game-16 (2) | there and tested |  | web/spawn6/net/test/table.mjs, web/spawn6/net/test/rooms.test.mjs | World6 |
| Places | 3 | none | there and tested |  | web/spawn6/net/test/table.mjs | Rooms |
| Object Access | 20 | game-25 (2), bush-doof (2), game-16 (2) | partly | confidence | web/spawn6/net/test/rooms.test.mjs, scripts/spawn6/convert.test.mjs | World6 |
| Lifecycle | 3 | game-25 (1), bush-doof (1) | there and tested |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| Spec Mutation (God Mode) | 1 | game-25 (1) | there, untested |  |  | World6 |
| Control | 4 | game-25 (1), game-28 (1), bush-doof (1), game-16 (1) | there and tested |  | web/spawn6/net/test/rooms.test.mjs, scripts/spawn6/convert.test.mjs | World6 |
| Trade | 1 | bush-doof (1) | there, untested |  |  | Rooms |
| Joints | 4 | bush-doof (2), game-16 (1) | partly | motor | scripts/spawn6/convert.test.mjs, web/spawn6/page/look.test.mjs | Physics |
| Ragdoll | 2 | none | partly | ragdoll | scripts/spawn6/convert.test.mjs | Physics |
| Hierarchy | 11 | game-25 (3), game-28 (1), bush-doof (4), game-16 (3) | partly | **replaces** | scripts/spawn6/convert.test.mjs, web/spawn6/net/test/rooms.test.mjs | World6 |
| DM Hooks | 2 | game-25 (1) | there, untested |  |  | World6 |
| Juice | 14 | game-25 (3), game-28 (3), bush-doof (6), game-16 (5) | there and tested |  | web/spawn6/net/test/rooms.test.mjs, web/spawn6/page/look.test.mjs | World6 |
| Animation Mixer | 2 | game-25 (1), game-28 (1), bush-doof (1), game-16 (1) | there and tested |  | scripts/spawn6/convert.test.mjs | World6 |
| Self | 27 | game-25 (4), game-28 (4), bush-doof (4), game-16 (5) | there and tested |  | web/spawn6/page/look.test.mjs, web/spawn6/net/test/rooms.test.mjs | World6 |
| The Local Player (On A Camera Rig Alone) | 1 | none | there and tested |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| The Spine (The Same Members Every Behavior Ctx Carries) | 2 | none | there and tested |  | web/spawn6/net/test/table.mjs, web/spawn6/net/test/rooms.test.mjs | World6 |
| State (The Compat Spellings Of Ctx.Self.State) | 2 | none | there and tested |  | scripts/spawn6/convert.test.mjs, web/spawn6/net/test/rooms.test.mjs | World6 |
| Properties (The Compat Spellings Of Ctx.Self.Feetposition / .Rotation) | 3 | none | there and tested |  | scripts/spawn6/convert.test.mjs, web/spawn6/net/test/rooms.test.mjs | World6 |
| Behavior Hooks | 31 | game-25 (9), game-28 (3), bush-doof (9), game-16 (6) | partly | **onCollide, onTriggerEnter**; onTriggerExit, onLiquidEnter, markKind, onLiquidExit, onSoundEnd, onOutOfBounds, onControlBegin, onControlEnd and 4 more | web/spawn6/net/test/rooms.test.mjs, scripts/spawn6/convert.test.mjs | World6 |
| ObjectProperties | 184 | game-25 (33), game-28 (12), bush-doof (58), game-16 (31) | partly | **collider, limit, colliders, blendIn, billboard, upright, cutout, trail, interval, friction, capsule, visibleTo and 4 more**; visibleInFirstPerson, alphaCutoff, pixelsPerUnit, normalStrength, flipX, sortingLayer, sortingOrder, ySort and 31 more | web/spawn6/net/test/rooms.test.mjs, web/spawn6/page/parts.test.mjs | World6 |
| PrimitiveBase | 5 | none | partly | materialKey, sockets | scripts/spawn6/convert.test.mjs | World6 |
| AtmosphereDef (full) | 68 | game-25 (16), game-28 (13), bush-doof (21), game-16 (17) | partly | **horizon, saturation, clouds, altitude, stars, milkyWay, moon, rain, timeOfDay, horizonTint, zenithTint, bands and 6 more**; turbidity, rayleighCoefficient, mieCoefficient, mieDirectionalG, rayleighColor, mieColor, groundAlbedo, sunDiskSize and 4 more | web/spawn6/net/test/rooms.test.mjs, web/spawn6/net/test/table.mjs | Draw6 |
| TerrainDef heightmap (full) | 48 | game-25 (8), game-28 (4), bush-doof (12), game-16 (7) | partly | textureScale, normalStrength, roughnessIntensity, antiTiling, macro, LiquidSpec | web/spawn6/net/test/rooms.test.mjs, scripts/spawn6/convert.test.mjs | World6 |
| InputAxisDef | 4 | game-16 (1) | there and tested |  | web/spawn6/page/bindings.test.mjs, web/spawn6/page/input.test.mjs | World6 |
| InputActionDef | 15 | game-25 (2), bush-doof (4), game-16 (3) | partly | Gamepads | web/spawn6/page/bindings.test.mjs, web/spawn6/page/input.test.mjs | World6 |
| ObjectSpec | 13 | game-25 (3), game-28 (1), bush-doof (3), game-16 (1) | partly | ObjectPropertiesSpec | web/spawn6/net/test/rooms.test.mjs, web/spawn6/net/test/table.mjs | World6 |
| Parenting (full) | 6 | game-25 (1), bush-doof (1), game-16 (1) | there and tested |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| UI rules (full) | 6 | game-25 (1), game-28 (1), bush-doof (1), game-16 (1) | there and tested |  | scripts/spawn6/convert.test.mjs | Page6 |
| ActPayloads | 139 | game-25 (9), game-28 (3), bush-doof (19), game-16 (14) | partly | **vs, damageNumber, cue, shake, stat**; crit, attachTo, decal, slash, edgeColor, edgeAlpha, bodyColor1, bodyColor1Alpha and 34 more | web/spawn6/net/test/rooms.test.mjs, web/spawn6/page/parts.test.mjs | World6 |
| AnimationFrameEvent | 3 | game-25 (1), game-28 (1), bush-doof (1), game-16 (1) | there and tested |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| AnimationKeyframeValue | 3 | none | there and tested |  | web/spawn6/net/test/table.mjs | World6 |
| AssetMetadata | 20 | game-25 (3), game-28 (2), bush-doof (3), game-16 (2) | partly | **clips, gait**; boundsVersion, gaitVersion, sockets, partsVersion, sprite2d, uploadedAt | web/spawn6/net/test/rooms.test.mjs, scripts/spawn6/convert.test.mjs | World6 |
| AssetPartEntry | 6 | none | partly | groundOffsetY, tris, confidence | web/spawn6/net/test/rooms.test.mjs | World6 |
| AssetSocketEntry | 6 | none | partly | groundOffsetY, boneOffset, confidence |  | World6 |
| AssetSprite2DEntry | 2 | game-16 (1) | there and tested |  | scripts/spawn6/convert.test.mjs | World6 |
| AtmosphereSunState | 7 | none | there and tested |  | web/spawn6/page/look.test.mjs, web/spawn6/net/test/table.mjs | World6 |
| Audience | 5 | none | there and tested |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| AuthoredClipFunction | 5 | none | there and tested |  | web/spawn6/net/test/table.mjs | World6 |
| BehaviorHealth | 1 | bush-doof (1) | there, untested |  |  | World6 |
| BehaviorHookHealth | 7 | game-25 (4), game-28 (2), bush-doof (4), game-16 (4) | there and tested |  | web/spawn6/net/test/rooms.test.mjs, web/spawn6/page/look.test.mjs | World6 |
| BespokeGeometrySpec | 21 | game-25 (3), bush-doof (6), game-16 (1) | partly | **colors**; textureRuns, lods, revision | web/spawn6/net/test/rooms.test.mjs, web/spawn6/page/parts.test.mjs | World6 |
| BoneInfo | 14 | game-25 (1), bush-doof (2), game-16 (1) | partly | **palm**; parentName, localPosition, currentWorldPosition, currentWorldRotation, currentWorldScale, fist, grip | scripts/spawn6/convert.test.mjs, web/spawn6/net/test/rooms.test.mjs | World6 |
| CameraAttachPositionSpec | 3 | game-25 (1), bush-doof (1) | there and tested |  | scripts/spawn6/convert.test.mjs, web/spawn6/page/parts.test.mjs | World6 |
| CameraCommon | 8 | game-25 (1), game-28 (1), bush-doof (1), game-16 (1) | there and tested |  | web/spawn6/page/parts.test.mjs, web/spawn6/net/test/table.mjs | World6 |
| CameraOrientationDef | 2 | game-25 (1), game-28 (1), bush-doof (1), game-16 (1) | there and tested |  | web/spawn6/page/look.test.mjs | World6 |
| CameraTargetView | 1 | game-25 (1), game-28 (1), bush-doof (1), game-16 (1) | there, untested |  |  | World6 |
| ClipPlane | 2 | bush-doof (1) | there, untested |  |  | World6 |
| Contact | 3 | none | there, untested |  |  | World6 |
| CreatorTabDef | 5 | game-25 (1), bush-doof (1), game-16 (1) | partly | shortcut | web/spawn6/net/test/rooms.test.mjs, web/spawn6/page/look.test.mjs | World6 |
| CrossingScopeQueryOptions | 6 | bush-doof (2) | there and tested |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| CubicBezierSpec | 3 | none | there and tested |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| CustomCameraDef | 10 | game-25 (3), game-28 (3), bush-doof (3), game-16 (4) | there and tested |  | web/spawn6/page/look.test.mjs, web/spawn6/net/test/rooms.test.mjs | World6 |
| EngineConfig | 26 | game-25 (6), game-28 (5), bush-doof (8), game-16 (7) | partly | targetFps, perfectPixelArt, simulation, tickRateHz | web/spawn6/page/look.test.mjs, web/spawn6/net/test/rooms.test.mjs | World6 |
| EngineInputAxes | 17 | game-25 (2), game-28 (2), bush-doof (2), game-16 (2) | there and tested |  | web/spawn6/page/input.test.mjs | World6 |
| EnterPlaceOptions | 3 | none | there and tested |  | web/spawn6/net/test/table.mjs, web/spawn6/net/test/rooms.test.mjs | World6 |
| FieldChunkGrid | 3 | none | there, untested |  |  | World6 |
| FieldChunkHandle | 5 | game-25 (1), bush-doof (1) | there, untested |  |  | World6 |
| FieldConfig | 1 | none | there, untested |  |  | World6 |
| FieldLayerHandle | 1 | none | missing | chunkKey |  | World6 |
| FilesAPI | 3 | bush-doof (1) | there and tested |  | web/spawn6/net/test/table.mjs, web/spawn6/net/test/rooms.test.mjs | World6 |
| ForceEntrySpec | 3 | none | partly | torque |  | World6 |
| FxState | 22 | game-25 (4), game-28 (1), bush-doof (4), game-16 (3) | partly | persistentCount, expectedAlive, expectedSize, totalExpectedAlive, totalAlive | web/spawn6/net/test/rooms.test.mjs, web/spawn6/net/test/table.mjs | World6 |
| GameUIDef | 1 | none | missing | startScreen |  | World6 |
| GodModeVisualSpec | 2 | none | there and tested |  | web/spawn6/net/test/table.mjs | World6 |
| InputPointer | 3 | none | there, untested |  |  | World6 |
| InputState | 8 | game-25 (3), game-28 (2), bush-doof (4), game-16 (4) | there and tested |  | web/spawn6/page/input.test.mjs, web/spawn6/page/bindings.test.mjs | Page6 |
| InputsDef | 8 | game-25 (2), game-28 (2), bush-doof (3), game-16 (2) | partly | reservedAxisAliasesReported | web/spawn6/page/bindings.test.mjs, web/spawn6/page/touch-plan.test.mjs | Page6 |
| JobError | 7 | game-25 (1), bush-doof (1), game-16 (1) | partly | deadlineExceeded, retryAfterMs, details |  | World6 |
| JobOptions | 7 | bush-doof (2) | partly | **retries**; deadlineMs, dedupeKey, onPart | web/spawn6/net/test/rooms.test.mjs, web/spawn6/page/parts.test.mjs | World6 |
| JobResult | 4 | game-25 (1), bush-doof (1), game-16 (1) | there and tested |  | web/spawn6/net/test/rooms.test.mjs, web/spawn6/net/test/table.mjs | World6 |
| JointBreakEvent | 4 | none | partly | jointId, cause, torque |  | World6 |
| JointOptions | 21 | bush-doof (3) | partly | targetAnchor, targetBone, stiffness, motor, maxForce, restLength, contactsEnabled, breakForce and 1 more | web/spawn6/page/bindings.test.mjs, web/spawn6/page/look.test.mjs | World6 |
| JumpCheckFloor | 2 | none | there and tested |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| JumpCheckMover | 13 | game-25 (1), bush-doof (5) | partly | **period**; periodFit, sampledSeconds, maxRun | web/spawn6/net/test/rooms.test.mjs, web/spawn6/page/bindings.test.mjs | World6 |
| JumpCheckResult | 19 | game-25 (2), game-28 (1), bush-doof (3), game-16 (1) | partly | **jumpSpeed, apex**; reachable, floorFrom, floorTo, maxRun, approximate, exact, capsuleRadius, capsuleHeight and 1 more | web/spawn6/net/test/rooms.test.mjs, scripts/spawn6/convert.test.mjs | World6 |
| LegacyCameraDef | 6 | game-25 (1), game-28 (1), bush-doof (1), game-16 (2) | there and tested |  | web/spawn6/net/test/rooms.test.mjs, web/spawn6/page/look.test.mjs | World6 |
| LightSpec | 19 | game-25 (2), game-28 (2), bush-doof (5), game-16 (5) | partly | **fan, penumbra, skyColor, groundColor, softness**; followCamera | web/spawn6/page/touch-plan.test.mjs, web/spawn6/net/test/rooms.test.mjs | Draw6 |
| LinePrimitiveSpec | 7 | bush-doof (1) | there and tested |  | web/spawn6/net/test/rooms.test.mjs | Draw6 |
| NoiseEvent | 6 | none | there and tested |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| NotifyDmOptions | 5 | game-25 (1), bush-doof (1), game-16 (1) | partly | cleetus | web/spawn6/net/test/rooms.test.mjs | World6 |
| ObjectAttachmentSpec | 5 | game-25 (1), bush-doof (2) | there and tested |  | web/spawn6/net/test/rooms.test.mjs, web/spawn6/net/test/table.mjs | World6 |
| ObjectQueryOptions | 9 | game-25 (1), bush-doof (1), game-16 (1) | partly | anyTags, excludeTags | web/spawn6/net/test/rooms.test.mjs, web/spawn6/net/test/table.mjs | World6 |
| ObjectQueryResult | 6 | none | there and tested |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| ObjectView | 38 | game-25 (6), game-28 (4), bush-doof (9), game-16 (6) | partly | mass, centerOfMass, inertia | web/spawn6/net/test/rooms.test.mjs, web/spawn6/net/test/table.mjs | World6 |
| OutOfBoundsEvent | 4 | game-25 (1), game-28 (1), bush-doof (1), game-16 (1) | partly | respawnPoint |  | World6 |
| OverlapOptions | 7 | none | partly | ignoreEntities, anyTags, excludeTags, includeSensors | web/spawn6/net/test/table.mjs | World6 |
| OverlapResult | 3 | none | partly | approximate | scripts/spawn6/convert.test.mjs | World6 |
| PlaceCreateOptions | 1 | none | missing | persistence |  | World6 |
| PlaceDef | 32 | game-25 (4), game-28 (4), bush-doof (7), game-16 (7) | partly | **instance**; returnDoor, pregenerate, persistence | web/spawn6/net/test/rooms.test.mjs, scripts/spawn6/convert.test.mjs | World6 |
| PlaceFieldHandle | 6 | game-25 (2), bush-doof (2), game-16 (2) | there and tested |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| PlaceFieldsHandle | 1 | none | missing | fieldName |  | World6 |
| PlaceObjectsCollection | 1 | none | there, untested |  |  | World6 |
| PlaceScopeHandle | 56 | game-25 (11), game-28 (7), bush-doof (18), game-16 (12) | partly | **emissiveIntensity**; returnDoor, pregenerate, persistence | web/spawn6/net/test/rooms.test.mjs, scripts/spawn6/convert.test.mjs | Rooms |
| PlaceStructureOptions | 3 | none | partly | author | web/spawn6/net/test/table.mjs, web/spawn6/net/test/rooms.test.mjs | Rooms |
| PlacesCollection | 1 | none | there, untested |  |  | Rooms |
| PlayerFriend | 3 | none | there and tested |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| PlayerGuild | 3 | bush-doof (1) | there and tested |  | web/spawn6/net/test/rooms.test.mjs | Rooms |
| PlayerMail | 7 | none | partly | topic, retracted | web/spawn6/net/test/rooms.test.mjs, web/spawn6/net/test/table.mjs | World6 |
| PlayerMailPerson | 2 | none | there and tested |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| PlayerParty | 3 | none | partly | leader | web/spawn6/net/test/rooms.test.mjs | Rooms |
| PlayerProfile | 10 | bush-doof (1), game-16 (1) | partly | **outfit** | web/spawn6/net/test/rooms.test.mjs | World6 |
| PlayerQueryResult | 26 | game-25 (3), game-28 (3), bush-doof (5), game-16 (5) | there and tested |  | web/spawn6/net/test/table.mjs, web/spawn6/net/test/rooms.test.mjs | World6 |
| PointsPrimitiveSpec | 5 | none | there and tested |  | web/spawn6/net/test/rooms.test.mjs | Draw6 |
| PositionSpec | 2 | bush-doof (1), game-16 (1) | there, untested |  |  | World6 |
| PresenceRow | 3 | none | there and tested |  | web/spawn6/net/test/rooms.test.mjs | Rooms |
| PrimitiveSockets | 2 | none | there, untested |  |  | World6 |
| RaycastHit | 18 | bush-doof (2), game-16 (3) | partly | **doors**; durableId, approximate, faceIndex | web/spawn6/net/test/rooms.test.mjs, web/spawn6/page/parts.test.mjs | World6 |
| RaycastProbeResult | 3 | game-25 (1), bush-doof (1), game-16 (1) | there and tested |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| RaycastVerdict | 7 | none | partly | queryable, pendingGeometry, pendingColliders, pendingColliderCount | scripts/spawn6/convert.test.mjs | World6 |
| RectangleSplineShapeSpec | 5 | none | there and tested |  | web/spawn6/net/test/rooms.test.mjs, web/spawn6/page/touch-plan.test.mjs | World6 |
| RoadHedgesSpec | 5 | none | partly | sides | web/spawn6/page/touch-plan.test.mjs, scripts/spawn6/convert.test.mjs | World6 |
| RoadLampPostsSpec | 5 | none | partly | sides, poleHeight | web/spawn6/page/parts.test.mjs | World6 |
| RoadMarkingsSpec | 6 | none | partly | centerLine, edgeLines, dashLength, gapLength | web/spawn6/page/touch-plan.test.mjs | World6 |
| RoadRoadsideSpec | 4 | game-16 (1) | missing | **hedges**; sidewalks, lampPosts, markings |  | World6 |
| RoadSidewalksSpec | 4 | none | partly | sides | web/spawn6/page/touch-plan.test.mjs, scripts/spawn6/convert.test.mjs | World6 |
| RotationSpec | 5 | game-25 (1), bush-doof (2), game-16 (2) | there and tested |  | web/spawn6/page/look.test.mjs | World6 |
| RoutingDef | 4 | none | partly | persistence, alwaysOn | web/spawn6/page/look.test.mjs | World6 |
| SaidLine | 7 | bush-doof (2), game-16 (1) | there and tested |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| ScatterBounds | 10 | none | there and tested |  | web/spawn6/net/test/rooms.test.mjs, web/spawn6/page/touch-plan.test.mjs | World6 |
| ScatterInstance | 10 | none | there and tested |  | web/spawn6/net/test/rooms.test.mjs, web/spawn6/page/look.test.mjs | World6 |
| ScriptedMaterialSpec | 46 | game-25 (4), game-28 (1), bush-doof (9), game-16 (2) | partly | **emissiveIntensity, alphaTest, warm, depthWrite, depthTest, renderOrder, blending**; polygonOffset, polygonOffsetFactor, polygonOffsetUnits, blendSrc, blendDst, blendEquation, blendSrcAlpha, blendDstAlpha and 11 more | web/spawn6/net/test/rooms.test.mjs, web/spawn6/page/look.test.mjs | Draw6 |
| SerializedVoxelTemplate | 4 | bush-doof (1) | there, untested |  |  | World6 |
| SharedPicture | 3 | none | there and tested |  | web/spawn6/page/touch-plan.test.mjs, web/spawn6/net/test/table.mjs | World6 |
| SoundEndEvent | 3 | game-16 (1) | there and tested |  | web/spawn6/page/parts.test.mjs | Page6 |
| SplineLightStripsSpec | 3 | none | there and tested |  | web/spawn6/page/touch-plan.test.mjs | Draw6 |
| SplineSample | 7 | none | there and tested |  | web/spawn6/net/test/table.mjs, web/spawn6/page/parts.test.mjs | World6 |
| SplineSpec | 32 | game-25 (3), game-28 (1), bush-doof (3) | partly | **cornerMode, poles**; snapToTerrain, yOffset, bulbSpacing, overlap, beltSpeed, lightStrips, roadside, poleHeight and 5 more | web/spawn6/net/test/rooms.test.mjs, web/spawn6/page/look.test.mjs | World6 |
| Sprite2DMetaSpec | 8 | none | partly | world_height, target_size, anchor_uv, content_box | web/spawn6/page/parts.test.mjs, web/spawn6/net/test/rooms.test.mjs | World6 |
| SqlAPI | 7 | game-25 (1), game-16 (1) | partly | **ts**; bookmark, restoredTo | web/spawn6/net/test/rooms.test.mjs, web/spawn6/page/bindings.test.mjs | World6 |
| StandardMaterialSpec | 64 | game-25 (6), game-28 (2), bush-doof (12), game-16 (4) | partly | **alphaTest, emissiveIntensity, warm, depthWrite, depthTest, renderOrder, blending**; oneWay, spill, normalMap, roughnessMap, metalnessMap, alphaMap, normalScale, textureScale and 19 more | web/spawn6/net/test/rooms.test.mjs, web/spawn6/page/parts.test.mjs | Draw6 |
| TerrainBrush | 3 | none | there and tested |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| TerrainOffset | 1 | none | there and tested |  | scripts/spawn6/convert.test.mjs | World6 |
| TomeCameraState | 2 | none | there, untested |  |  | World6 |
| TomeEventMeta | 11 | bush-doof (1), game-16 (2) | there and tested |  | web/spawn6/net/test/rooms.test.mjs, web/spawn6/page/look.test.mjs | World6 |
| TomeEventOptions | 2 | game-25 (1), game-28 (1), bush-doof (1), game-16 (1) | there and tested |  | web/spawn6/net/test/table.mjs, web/spawn6/net/test/rooms.test.mjs | World6 |
| TradeReceipt | 5 | bush-doof (1) | there and tested |  | web/spawn6/net/test/rooms.test.mjs | Rooms |
| TraverseCheckOptions | 4 | none | partly | includeDynamicBodies, ignoreEntities | web/spawn6/net/test/table.mjs, web/spawn6/net/test/rooms.test.mjs | World6 |
| TraverseCheckResult | 17 | game-25 (2), game-28 (1), bush-doof (3), game-16 (1) | partly | **riser**; traversable, blockedAt, blockedBy, maxStep, slopeDeg, maxSlopeDeg, clearance, requiredClearance and 4 more | web/spawn6/net/test/rooms.test.mjs | World6 |
| UIDef | 1 | none | there and tested |  | scripts/spawn6/convert.test.mjs | World6 |
| UnderwaterSpec | 6 | none | partly | distortion | web/spawn6/page/parts.test.mjs | World6 |
| UpdateSchedule | 3 | game-25 (1), bush-doof (1), game-16 (1) | there and tested |  | web/spawn6/net/test/rooms.test.mjs, web/spawn6/net/test/table.mjs | World6 |
| UpdateScheduleNearRule | 2 | none | there and tested |  | web/spawn6/page/parts.test.mjs, web/spawn6/net/test/rooms.test.mjs | World6 |
| ViewAPI | 29 | game-25 (1), bush-doof (4), game-16 (2) | partly | physicsMs, fxMs, memoryMB, gpuMemoryMB, renderScale, netInBytes, netOutBytes, netInMessages and 1 more | web/spawn6/net/test/rooms.test.mjs, web/spawn6/page/touch-plan.test.mjs | World6 |
| ViewCamera | 10 | bush-doof (2) | there and tested |  | web/spawn6/page/parts.test.mjs, web/spawn6/net/test/table.mjs | World6 |
| ViewCameraPose | 6 | none | there and tested |  | web/spawn6/page/parts.test.mjs | World6 |
| VoxelCoord | 1 | none | there and tested |  | web/spawn6/net/test/table.mjs | World6 |
| VoxelFillOptions | 2 | none | there and tested |  | web/spawn6/net/test/rooms.test.mjs, web/spawn6/net/test/table.mjs | World6 |
| VoxelMarkFillOptions | 3 | game-25 (1), game-28 (1), bush-doof (1), game-16 (1) | there, untested |  |  | World6 |
| VoxelMarkOutlineOptions | 3 | none | partly | inflate |  | World6 |
| VoxelMarkPulseOptions | 2 | none | there and tested |  | scripts/spawn6/convert.test.mjs | World6 |
| VoxelQueryHit | 2 | none | there and tested |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| VoxelQueryOptions | 4 | none | there and tested |  | web/spawn6/page/parts.test.mjs, web/spawn6/net/test/rooms.test.mjs | World6 |
| VoxelRaycastHit | 7 | game-16 (1) | there and tested |  | web/spawn6/page/parts.test.mjs, web/spawn6/net/test/rooms.test.mjs | World6 |
| VoxelRaycastOptions | 3 | none | there and tested |  | web/spawn6/page/parts.test.mjs, web/spawn6/net/test/table.mjs | World6 |
| WaterMaterialSpec | 29 | none | partly | underwater, waveIntensity, waveFrequency, waveHeightScale, flowDirection, flowSpeed, normalScale, detailNormalStrength and 17 more | web/spawn6/net/test/rooms.test.mjs | Draw6 |
| WorldBoundsDef | 1 | game-25 (1), game-28 (1), bush-doof (1), game-16 (1) | there, untested |  |  | World6 |
| builtin/physics | 25 | game-25 (2), bush-doof (1), game-16 (3) | partly | **collider**; overlapPoint, overlapSegment, traverseCheck, jumpCheck, getInputRay, lockedAxes, ignoreEntities | web/spawn6/net/test/table.mjs, web/spawn6/net/test/rooms.test.mjs | Physics |
| builtin/tween | 6 | game-25 (2), game-28 (2), bush-doof (3), game-16 (2) | there and tested |  | web/spawn6/net/test/rooms.test.mjs, web/spawn6/page/parts.test.mjs | World6 |
| builtin/spline | 5 | none | there and tested |  | web/spawn6/page/bindings.test.mjs | World6 |
| builtin/math | 12 | game-25 (4), game-28 (4), bush-doof (5), game-16 (3) | there and tested |  | scripts/spawn6/convert.test.mjs | World6 |
| builtin/vec3 | 16 | game-25 (1), game-28 (1), bush-doof (1) | there and tested |  | web/spawn6/page/look.test.mjs, web/spawn6/net/test/table.mjs | World6 |
| builtin/easing | 23 | game-25 (1), game-28 (1), bush-doof (1), game-16 (1) | there, untested |  |  | World6 |
| builtin/nav | 6 | game-25 (1), game-16 (1) | partly | ignore | web/spawn6/net/test/rooms.test.mjs | World6 |
| builtin/path | 9 | game-25 (1), bush-doof (2), game-16 (1) | there and tested |  | web/spawn6/net/test/rooms.test.mjs, web/spawn6/page/parts.test.mjs | World6 |
| builtin/ballistics | 4 | none | there and tested |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| builtin/room-routing | 5 | bush-doof (1) | partly | pickRoom |  | Rooms |
| builtin/terrain | 9 | game-25 (1), game-28 (1), bush-doof (2), game-16 (1) | there and tested |  | web/spawn6/net/test/rooms.test.mjs | World6 |
| builtin/noise | 15 | game-25 (3), game-28 (1), bush-doof (3), game-16 (1) | there and tested |  | web/spawn6/net/test/table.mjs | World6 |
| builtin/voxels | 24 | game-25 (6), game-28 (3), bush-doof (9), game-16 (3) | there and tested |  | web/spawn6/net/test/table.mjs, web/spawn6/page/bindings.test.mjs | World6 |
| builtin/vibe | 54 | game-25 (9), game-28 (2), bush-doof (26), game-16 (10) | partly | **banks** | web/spawn6/net/test/rooms.test.mjs, web/spawn6/page/parts.test.mjs | World6 |
| builtin/fx | 132 | game-25 (30), game-28 (12), bush-doof (40), game-16 (21) | partly | **depthTest, textures**; sortingLayer, sortingOrder | web/spawn6/net/test/rooms.test.mjs, scripts/spawn6/convert.test.mjs | World6 |
| builtin/tsl | 137 | game-25 (22), game-28 (12), bush-doof (33), game-16 (7) | partly | **toVar, screenUV, negate, oneMinus, mx_noise_float, Loop, audioLevel, audioSpectrum, positionView, sceneDepth, atan, mx_worley_noise_float and 3 more**; vertexColor, sceneDepthAt, depthFade, viewportSharedTexture, materialColor, materialOpacity, materialEmissive, billboarding and 45 more | web/spawn6/net/test/rooms.test.mjs, scripts/spawn6/convert.test.mjs | Draw6 |
| builtin/three | 134 | game-25 (18), game-28 (6), bush-doof (23), game-16 (9) | partly | **MeshStandardNodeMaterial, colorNode, opacityNode, cdn, viewDir, blending, MeshBasicNodeMaterial, AdditiveBlending, portal**; LineBasicNodeMaterial, linewidth, vertexNode, SpriteNodeMaterial, PointsNodeMaterial, sizeNode, sizeAttenuation, StorageTexture and 60 more | web/spawn6/net/test/rooms.test.mjs, web/spawn6/page/parts.test.mjs | Draw6 |
| builtin/lighting | 18 | game-25 (3), game-28 (2), bush-doof (2), game-16 (1) | partly | **sunDirection, sunRadiance, rain, toward**; ambientRadiance, windDirection, windSpeed, windTravel, fogColor, sunVisibility, lightsAt, lightCount and 2 more |  | Draw6 |
| builtin/water | 44 | game-25 (2), game-28 (1), bush-doof (5), game-16 (1) | partly | **sunDirection, gust**; waterRippleSlope, waterFoam, waterFoamField, waterFoamFieldLod, waterFoamCoverage, waterTransmittance, waterMedium, waterUnderwaterDistortion and 19 more | web/spawn6/page/parts.test.mjs, scripts/spawn6/convert.test.mjs | Draw6 |
| builtin/env | 9 | game-25 (1), bush-doof (2), game-16 (2) | partly | **rain, cloud**; charge | scripts/spawn6/convert.test.mjs, web/spawn6/page/parts.test.mjs | World6 |
| builtin/postfx | 53 | game-25 (10), game-28 (6), bush-doof (17), game-16 (5) | partly | **saturation, temperature, chromaticAberration, bloom**; scanlines, dotScreen, dof, pixelate, viewZ, viewZAt, skyVisibility, previousUv and 5 more | web/spawn6/net/test/rooms.test.mjs, scripts/spawn6/convert.test.mjs | Draw6 |
