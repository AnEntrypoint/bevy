# Spawn games on bevy

One command turns a downloaded Spawn 7 game into a site that runs on GitHub Pages with bevy, avian and wireweave:

    node scripts/spawn/convert.mjs <game dir> <out dir>

It is general. Nothing in it names a game. What it cannot carry over is listed in `<out>/CONVERSION.md`, by file and line, and the command exits 2 when a game uses such a thing on a path that runs.

## What a Spawn game is

A folder of JS, YAML and WGSL over a small core: typed memory shared between players, a tool order, a shader linker and a canvas. The library (`lib/...`, 901 files) is written on the same core, and Spawn's reference says library code is game code, free to read and change. So the core is what has to be written; the library is converted with the game.

The core is written from the public reference and from how the library and the games call it. Spawn's own engine code is not copied, read or shipped.

## Parts and owners

| Part | Files | Does |
|---|---|---|
| Converter | `scripts/spawn/` | reads the tree and world.yml, resolves files and library, turns YAML into things, rewrites JS, turns `${f.wgsl}` into WGSL, reads library and `cdn/` assets from its caches, writes the site, its Pages workflow and the report |
| Memory and time | `web/spawn/core/`, `crates/spawn/src/memory.rs`, `near.rs` | things, properties, spawn, destroy, having, changed, gone, near, intersecting, crossed, groups, tools in order, frames, laws, time, random |
| Drawing | `crates/spawn/src/draw/`, `web/spawn/draw/` | links WGSL, meshes, lods, chunks, instances, passes, textures, cameras, post, picking, readback, on bevy's RenderDevice and render schedule |
| Physics | `crates/spawn/src/physics/`, `web/spawn/lib/physics/` | avian behind the exports of `lib/physics`, `lib/ray` and the joint, piece and liquid parts |
| Device | `web/spawn/device/` | input fields' raw sources, pointer, canvas, boxes, files, storage, me, sound context, workers, haptics, page |
| Players | `web/spawn/net/` | rooms and invites over wireweave, who runs a line, field sync, joining late, what is kept |

`crates/spawn` is the native-testable crate. `wasm-spawn/` is the cdylib (own workspace, same `[patch]` lines as `wasm-game`) that starts bevy and exports the functions the JS calls. Its owner is Drawing.

## Rules between parts

1. Memory lives in wasm. Each property is a table of columns in bevy's world, indexed by a thing's row; JS reads and writes the columns through typed array views, remade when wasm memory grows. No serialisation per field.
2. On the GPU all shared fields are in one storage buffer of u32 words. A field's accessor (`property_field(k)`) is generated with its offset. Only changed ranges are uploaded. This keeps a shader within the storage buffer limit whatever the number of properties.
3. JS game code runs in the page. Bevy's fixed schedule calls the tool step; bevy's frame calls the frame handlers. Order per tick: remote changes, `input/input.js` and `frame/frame.js`, steps of single things, the listed tools, library mains, physics, `on tick`, flush and watchers, sync out.
4. The converter's JS rewrite is the only place where language rules are implemented (who runs a line, adding with += across players, `Date` and `Math.random` per device, statement identity). It calls `core.*` functions that Memory and Players own. The list of these is `web/spawn/core/contract.mjs`; every name in it has one line saying who provides it.
5. A core name the library or a game reads and nobody provides is an error at conversion, by name. `scripts/spawn/check-contract.mjs` compares the free names and special exports used by library and game with the contract.
6. A library file is replaced only where bevy or avian does the job (physics, rays). A replacement keeps every export the rest of the library imports.
7. The network is wireweave as `web/shell/net.mjs` uses it. No new transport, no protocol change, no server. Server jobs (saves on a server, trading, models that write, notifications) have no host on Pages: the converter reports each use and the call answers as Spawn does when the service is away. What a player keeps is stored in that player's browser.
8. No game token, key or account name reaches the output.
9. No comments in source. Facts go here once checked.

## Two generations of games

The converter reads the generation from the tree and picks the front end; the command, the output, the engine (`spawn_bg.wasm`), avian and wireweave are the same.

| Generation | Sign | Front end |
|---|---|---|
| Spawn 7 | `world.yml`, `engine.core` in `world.config.yaml`, or things in YAML with properties | `scripts/spawn/`, `web/spawn/` |
| Spawn 6 | `.spawn/engine.yaml` semver 6, `places/<place>/cells/*.scene`, `templates/`, `scripts/` with `ctx` | `scripts/spawn6/`, `web/spawn6/` |

Spawn 6 parts:

| Part | Files | Does |
|---|---|---|
| Reader | `scripts/spawn6/` | config, places, scene cells, templates with overrides, mods, `builtin/*` imports, `/cdn/` assets; writes the site with the same Pages workflow and report |
| World | `web/spawn6/world/` | rows, the scopes `ctx.world/place/self/session` with their layering, the verbs, behaviours and hooks, `sleep`/`after`/`emit`/`on`, `sim.js` with the changed cursor, places, queries, `builtin/math`, `vec3`, `spline`, `tween`, `nav` |
| Drawing | `web/spawn6/draw/` | three.js (MIT, vendored) is the scene description and the TSL compiler only: its node builder gives WGSL and bindings, and the bevy engine of `wasm-spawn` draws them. No three.js renderer owns a device |
| Page | `web/spawn6/page/` | `scripts/ui.js` HTML in a sandboxed frame, name tags, actions and axes, touch, pointer lock, audio, worklets, storage; shares `web/spawn/device/` |
| Physics | `web/spawn6/physics/` | the `physics` field, `builtin/physics`, joints, ragdolls and the character on `crates/spawn/src/physics/` |
| Rooms | `web/spawn6/net/` | the host runs the shared behaviours and `sim.js` and sends row changes; a player's own row is predicted on its page. Uses `web/spawn/net/` |

The reference is `/workspace/extra/site/docs/*.html` (67 articles) and each game's AGENTS.md; `src/script/prelude.js` and `testdata/spec-world` are this repository's own native implementation and fixture of the same API. The engine's source is not copied or read.

Corpus: game-25, game-28, bush-doof (Spawn 6); game-68, game-70, game-71, wild-walkers (Spawn 7). bush-synth is a web synthesizer without a Spawn tree and not an input. `docs/SPAWN_CAPABILITIES.md` lists each feature, the games that use it, its state here and its witness.

## Checks

Node tests beside each JS part (`node --test 'web/spawn/**/*.test.mjs' 'scripts/spawn/**/*.test.mjs'`; the folder form finds nothing), `cargo test -p jayzee-spawn` in CI, WGSL of both games through naga, then the converted games in Chromium on this host's GPUs: host and joiner in one room, pictures from start, play and a reload. `spawn preview` of the same commit is the reference picture.

Inputs: `/data/workspace/game-70` (output `/data/workspace/junkers`) and `/data/workspace/game-71`. Neither is changed.

## Working facts

- Exit codes: 0 everything carried over, 2 something the game uses was not (listed in the report), 1 the command failed.
- Caches: the library in `target/spawn-library/<build>`, where `<build>` is the stamp the library door writes on the first line of every file it hands out ("of Spawn's build …"). The page's `at` is not used, because the library changes under one `at`. A conversion with a token asks the door for one file to learn the stamp of today, so a folder never holds two builds; a file with another stamp during a run restarts the conversion. The newest held folder is taken only when Spawn cannot be asked, or with `--offline` or no token. Every named import is checked against its target's exports, and one that is missing is a gap (`scripts/spawn/convert.mjs` `unexported`). Also: a game file taken out of the library gets the textures, and the passes that draw them, that the library's file of today has and it lacks; the door leaves some files out of its list, so a relative import of an unlisted file is asked for by name), assets in `target/spawn-assets` by the SHA-256 of their name. Assets are public at `https://www.spawn.co/core/_/cdn/<name>`; HEAD answers 404 there, a GET with a Range header answers the size. Some are 25 MB, and names can share one file (same etag).
- Files a maker keeps for an agent never ship because a string mentions them (a list of a world's files names them all): `AGENTS.md`, `CLAUDE.md`, `workshop/`, documents at the root, `architecture.txt` and documents under `mods/` (`MAKER_NOTES` in `assets.mjs`). A literal `files.bytes` of such a path still ships it. `world.facts.yaml` is Spawn's record of imports, not things. A `cdn/` name the store lacks and only prose mentions is listed, not a gap.
- A thing is a whole number from 2^17 to 2^30 - 1; no thing is null. Things laid by files keep their number after a reset. Rows of ended things are reused only once more than 1,024 are spare. A game's own names on a thing stay on that device.
- `WeakMap`, `WeakSet` and `WeakRef` of page files come from `web/spawn/core/weak.mjs`, which also takes things as keys; workers keep the browser's own. A property cannot be named after something every number has, such as `toFixed`.
- The outermost loop over things, including a `withAuthority` list, decides whose device runs its lines. Inner loops do not change that, and a `break` leaves it standing until the function ends. This follows from the library's comments and its behaviour, not from the reference.
- All pages in one process share `Number.prototype`, so a test with several pages calls `seat()` and `share()` of `web/spawn/core/pages.mjs`.
- `--media=remote` writes `media.json` instead of the pictures; the site's Pages workflow fetches them once on Actions, stores them smaller in that repository's release `media` and makes a preview of at most 256 px for each over 300 KB. The page starts on the previews.
- A `--library` build older than the game converts with exit 0 and then fails as the game runs (wild-walkers on `oef0820`: its mesh colours are refused, so no walker is built). Convert without `--library`. A part whose mesh cannot be built, or a file the site lacks, is named in a red note on the page, and `spawn-compare.cjs` fails on that note.
- `--offline` converts from the caches only. `--refresh` can need `--world <id>`, because the door answers 403 without it for some worlds.
- GitHub Pages has to be turned on once in the settings of a new repository.
- Not covered: headsets, voice, parties, server jobs, clips kept by Spawn, names of assets that only exist while the game runs, a growing list of positions shared between players, the builder's tools. Each use is in the report.
- A room that a player keeps is dropped when the build changes. A player's id is not proven cryptographically.
- Workers are started through the device's `Worker`, because their address has to be made from the site's root.
- Order in a frame: no tick due, `device.still(seconds)`; one tick, `beat` and the tick; more ticks, `still`, the earlier ticks, `beat`, the last tick. So a press, a release and the hand's motion are seen exactly once at any frame rate, and a `frame` handler reads `.pressed` and `.released` as 0 in a frame without a tick. Any stand-in device given to `lay()` needs `still()`.
- A plain address is the room `main`, so everybody who opens a published game meets, as on Spawn; `room.maxPlayers` sends the next one to `main-2`. A plain page starts at once and joins when it hears a host; a host of a `main` room that stayed 8 s takes term 1, so a newcomer or an old kept world never takes a running room over.
- A room whose name starts with a dot is not kept in the browser.
- A chat channel may say `{ post, slow, waits }`: `post: false` is only read, `slow` is seconds between a player's messages, `waits` keeps the last 50 notes in each browser and the host hands them to who arrives. Spawn keeps them on its server, so here they last only as long as some player's browser has them.
- An invited page runs nothing of the game until the room has arrived (8 s without an answer, 15 s at most), then draws one picture before its first step, because library parts read the main camera there.
- `{data}` jobs (`core/data.mjs`) keep their streams in the browser (IndexedDB `spawn-data:<id>`): player scope on the player's own device, region, analytics and service on the room's host, so shared data differs between browsers and does not move to a next host. `publish`, `history`, `restore` and reading another world are refused or lost.
- A `{sql:{durable}}` job keeps its first reply for (player, file, actionId) in the tables themselves.
- A schema of `{ is: "bool" }` alone is a property with a field named `is`; `isOneValue` in `web/spawn/core/layout.mjs` is the one rule for core and converter.
- Decoded sounds must carry `peak`, `loudest`, `mean` and `first`. `canvas.faces()` returns the same row object for a font each time. `mainCamera` is the thing itself; its angle is `mainCamera.camera`, and it says `right`, `up` and `forward`. Chrome refuses a WGSL function that ends in `discard` without a `return`, so the linker adds one.
- Pages serves the engine gzipped (28 MB, 5.6 MB on the wire). `files[].at` in `media.json` keeps the original names for matching; `first.media` lists the stored ones.
- `scripts/spawn-room-witness.cjs <site dir or address> <pictures>` plays two pages in one room; `scripts/lib/site-mirror.cjs <address> <cache>` fills the local copy first, so a live site is fetched once over one slow connection. The `spawn-live` workflow (push `live/<owner>/<repository>` or give the address) opens a live site with everything allowed; its software renderer loses the device before the first picture, so it proves files, not looks.
- No STUN or TURN server is used (the owner's rule), so two players behind different home routers may not reach each other directly. Both pages of the witness run on one computer and cannot show this.
