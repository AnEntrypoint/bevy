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

## Checks

Node tests beside each JS part (`node --test 'web/spawn/**/*.test.mjs' 'scripts/spawn/**/*.test.mjs'`; the folder form finds nothing), `cargo test -p jayzee-spawn` in CI, WGSL of both games through naga, then the converted games in Chromium on this host's GPUs: host and joiner in one room, pictures from start, play and a reload. `spawn preview` of the same commit is the reference picture.

Inputs: `/data/workspace/game-70` (output `/data/workspace/junkers`) and `/data/workspace/game-71`. Neither is changed.

## Working facts

- Exit codes: 0 everything carried over, 2 something the game uses was not (listed in the report), 1 the command failed.
- Caches: the library in `target/spawn-library/<build>`, assets in `target/spawn-assets` by the SHA-256 of their name. Assets are public at `https://www.spawn.co/core/_/cdn/<name>`; HEAD answers 404 there, a GET with a Range header answers the size. Some are 25 MB, and names can share one file (same etag).
- A thing is a whole number from 2^17 to 2^30 - 1; no thing is null. Things laid by files keep their number after a reset. Rows of ended things are reused only once more than 1,024 are spare. A game's own names on a thing stay on that device.
- `WeakMap`, `WeakSet` and `WeakRef` of page files come from `web/spawn/core/weak.mjs`, which also takes things as keys; workers keep the browser's own. A property cannot be named after something every number has, such as `toFixed`.
- The outermost loop over things, including a `withAuthority` list, decides whose device runs its lines. Inner loops do not change that, and a `break` leaves it standing until the function ends. This follows from the library's comments and its behaviour, not from the reference.
- All pages in one process share `Number.prototype`, so a test with several pages calls `seat()` and `share()` of `web/spawn/core/pages.mjs`.
- `--media=remote` writes `media.json` instead of the pictures; the site's Pages workflow fetches them once on Actions, stores them smaller in that repository's release `media` and makes a preview of at most 256 px for each over 300 KB. The page starts on the previews.
- `--offline` converts from the caches only. `--refresh` can need `--world <id>`, because the door answers 403 without it for some worlds.
- GitHub Pages has to be turned on once in the settings of a new repository.
- Not covered: headsets, voice, parties, server jobs, clips kept by Spawn, names of assets that only exist while the game runs, a growing list of positions shared between players, the builder's tools. Each use is in the report.
- A room that a player keeps is dropped when the build changes. A player's id is not proven cryptographically.
- Workers are started through the device's `Worker`, because their address has to be made from the site's root.
