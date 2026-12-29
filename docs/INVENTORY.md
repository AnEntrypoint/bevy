# Improvement inventory

Ranked by what a viewer sees first, then by measured cost. Every row names its evidence. Costs are ms of main thread per second from the `lag-new-2` profiles of 2026-12-22 (NVIDIA, taken with both GPU browsers running, so read them as a ranking, not as absolute times).

## Seen on screen

1. Fixed: dark band with a stepped edge between the sea and the horizon (cruise on both GPUs, one spot of the plain page). Two causes: the sky took the ground tangent in true kilometres although the camera is scaled into the 6360 km atmosphere, and the limb halo switched on in one step at eye level.
2. Fixed: the yellow band above the horizon in cruise. Below eye level our halo faded where the reference keeps it; it now equals the reference there (`?skyhalo=0` for the old one).
3. Done: LOD popping. A refining patch starts on its parent's surface and eases to its own in 0.5 s (`?lodmorph=0` for the old jump). Before, 131 patches jumped by more than 2 px in 10 s of cruise, the largest by 12 px; on screen, frames where more than 100 of 11,520 cells jump went from 4-5 to 0 (NVIDIA) and 60-66 to 21-28 (AMD) in 25 s. Then, for what still jumped on AMD: a slow frame moved the morph by a big share, so it now moves at most one short step per frame (to be confirmed by the next pop count).
   Also fixed: the cruise camera flew under the sea for about 7 of every 20 s, which showed as whole-screen jumps (5,500 to 7,200 of 11,520 cells in one frame; now about 200 at most on both GPUs).
4. Done: the per-commit terrain check also measures the horizon in the cruise shots (dark notch, rows of saturated sky), and accepted images are named in `scripts/image-baseline.txt`.

## The live game (handed over by oscraft, 2026-12-22)

17. Written, in verification: the live game draws the 3D scene with the unit models its packs name (279, fetched on demand). Written, not yet compiled or seen: the models idle, walk, run, swing, cast, channel and die on their skeletons, timed by the swing and cast state the engine hands the scene. The 24 bota heroes came with binds that hold no pose, so `scripts/pack-game-models.mjs` rigs them again from the joints marked in `scripts/hero-joints.json`; all 24 pass the walk test and play the clips within the bounds of the models that already animate, measured by script. Left: 12 animal shapes on human rigs move by the whole-body motion (bob, recoil, topple) instead.
18. Written, in verification: every rule module of `docs/OSCRAFT_HANDOFF.md`, the draft and lobby modes, and the HUD. oscraft's 26 findings of 2026-12-23 are written: endless spawning, the win by the ancient, seats and reloads, hosting from the page, denies, the ping wheel, creep spells, 127 heroes, 50 sounds, models fetched from the lobby on. Left: talents have no texts in the source, items and abilities show as text because the packs have no icons, and the program is 18 MB.

19. The release game holds 60 fps on a Kaggle T4 with the planet around the map (p50 16.5 ms, p99 31.4, worst 59 ms outside the checks' own screenshots; the 530 ms frame in each earlier run is gone since pipelines are made asynchronously; 27.9 fps before the GPU ground and the quick live hash). No shader compiles after the scene is complete. The main thread is 44% busy (54-62% before the frame cost work of 2026-12-23). Next by cost, in ms/s: the match tick (36), shadow passes and culling (28), the UI buffers (`prepare_uinodes`, 16, was 29) and layout (5, was 15), transforms (8). Opening a match still has one 139 ms frame: match ticks, rendering and ground baking.
20. Left from the item data of 2026-12-23: the regeneration of Enchanted Mango, block and maim of Crimson Guard, Octarine's two rates of spell lifesteal, the cleave of Battle Fury, two Eul's Scepters adding their speed, `hp_regen_amp` that nothing reads, and 165 items without 6.88g code. Bots use only the salve and Blink of the items they buy. Attributes of Morphling, Storm Spirit, Lina and Pugna differ from their tooltips. The Defeat screen, an ending by the ancient and the result window after a long match have not been seen in a browser.
21. Converted Spawn games: 2,000 awake bodies cost Avian 15.1 ms a step against 10.5 of the library's solver; moving 20,000 things costs 3-7 ms a tick; clips kept by Spawn's servers have no replacement.
22. Converted Spawn games, open since 2026-12-24: a dense pile of 2,000 crates costs 42-47 ms a step on CI (400 towers 6.5-6.8, at rest under 0.1), and 121 walking characters 21-36 ms on a busy host; the Spawn 7 solver replacement is still slower than the library's own (27 against 15 ms at load 45-75). No converted game has been timed at 60 fps on a quiet host.
23. Converted Spawn games, limits without a server: `text:check` passes every text unread; mail, purchases, `notifyDm`, image and video jobs answer that the service is away; `prompt`, `llm:*` and `jev:decide` need a model built into the player's browser; a room's tables live with its host, and what changed after the last sending is lost when the host vanishes; the channel rules of a game's `chat.js` are not applied.
24. The shore's near-water sheet compiles in 6.4 s on NVIDIA, because it holds the whole open-sea shader (4.4 s of it), which it needs only at its outer rim. A short near-water function with the open-sea mesh showing through at the rim should halve it.

25. The jelly and cloth solver reads its fixed scene points (posts, rail, stump) from storage and solves the cloth in workgroup memory in /data/workspace/beach commit 2980916, about twice as fast there. Ours still does neither; take both and require the twin test's figures.
26. Converted games on the integrated GPU show 11-31 pictures a second (game-70, two players, 2026-12-24). Lead: a drawing size that follows the pace and an edge-following enlargement, as in /data/workspace/beach/runtime/{scale,present}.js. Only for a game the speed table shows to be held up by the GPU, and never for a picture the game itself draws small and enlarges in blocks.
27. The vendored wireweave (f7003d8) connects directly first and seals room signalling (7b27be20). No CI run witnesses it: `scripts/direct-witness.cjs` is run by hand, and its `relayed` case tests a TURN server, which `specs/wireweave-direct.md` no longer allows as a shipped path.
28. The beach walk on `?play=1` has no visual witness for the player's requests of 2026-12-28: foam from wading, stronger waves, believable palm breakage, precise digging and a steady frame rate. Foam on a thrown lip has no test that it runs forward faster than the face below, and short parallel stripes remain in the foam of a breaking wave (they come from the carried drift field).
29. Converted Spawn 7 games still run 118 library APIs from Spawn's own library (`docs/SPAWN_SUPPORT.md`); the owner's decision of 2026-12-28 is that bevy implements them.
30. `docs/SPAWN_SPEED.md` is from 4fa1ead6 and one GPU: converted games have changed since, and no game has a list of its remaining costs with causes.

## Main thread

5. Done: the sea is one mesh of fixed slots and only changed tiles are written (cruise 32-36 to about 7-8 on both GPUs). What remains, about 6-7, is the per-selection pass over every selected leaf and the land heights.
6. Done: `prepare_cull` 24-35 to 8-11 ms/s in the flight and turn (17-19 for turn on AMD): one flat row per chunk settles most chunks, and the order sorts packed keys only when the eye moved enough.
7. `prepare_atlas` 10-11 in cruise (was 11-13): record centres are placed once per frame and tested per view from one flat list. About half of what is left is the cull itself.
8. `plan_leaves` 7-9 in cruise (0.5 in first view, 2 in the flight since the selection lag).
9. Done: the ball on the plain page keeps rolling, and its one ground contact is solved directly, bit for bit as Avian does. Its cost against the old 23-28 is still to be read from Kaggle.
10. `retire_patches` 5-6 in cruise, linear in live patches (about 1700 live). A tighter allowance for out-of-view shields was measured in two alternating rounds per GPU and changed neither the live count nor the time, so it was dropped.
11. Render schedule overhead (`run` 24-29, `get_component_and_ticks` 10): the number of systems that run each frame on a planet page.

## Garbage collection and size

12. Fixed: cruise majors had gone from 2 to 4 per minute with the overlap fix (patches built three times as fast, each job with its own promises and messages); jobs and results are packed now and the count is back. Still open: each major collection costs V8 work per compiled wasm function: 119,919 functions, 61.5 MB. Fat LTO gave 106,176 functions but no clear gain per collection.
13. Transfer size: the wasm is 44.8 MB (was 61.5) since the tree meshes and terrain textures became two fetched files (14.4 MB), and the renderer process uses about 120 MB less. CI checks the gzipped size of every shipped file against `scripts/wasm-size-budget.json`. The tree layers (0.4 MB) moved into the tree pack. Left in every worker: climate and sea bias (2 MB), which the workers read, and the sky tables (0.65 MB), which the first frame needs.

## Tests and tools

14. Done: the wall-clock streaming tests take turns, so `planet_lod` tests pass in parallel.
15. Kaggle T4 comparisons hold only within one run; pump-worker memory is unmeasured.
16. Done: `scripts/check-robustness.sh` covers canvas resize, a WebGPU adapter without timestamp queries, a lost device (the page reloads once) and whole-screen jumps. The per-commit check runs it.

## Replacements of the old way, with the reason (2026-12-22)

- Waves are fixed to the planet and the shared clock, not to the camera: two players at one spot saw different waves.
- Wind and weather are 3D noise over the planet instead of a field per cube face: they jumped at face edges.
- A weather front eases as a function of the tick, instead of frame-time easing on screen: the sea of the rules and the drawn sea differed for about 4 s.
- Resting broken bodies are kept encoded and the limit is 8192 instead of 256: strikes past the limit did nothing.
- Sand settles under a fixed budget per tick: mass digging could stretch a tick.
- Loose bodies are stepped by the host only, in a private Avian world, and guests extrapolate from the shared waves; the beach moved them on the GPU, where players could not agree.
- A client whose state differs from the host's replays or repairs it, instead of staying out of step. Late attacks and casts are dropped instead of firing seconds late.
- Bots shop at catalogue cost and choose only targets they may attack, unlike `bot_lib.lua`: some stood still or never shopped.
- A bot whose list is bought trades Blink and then one more item for dearer ones, unlike `bot_lib.lua`: a fed bot sat on 10,315 gold with six items.
- One hit no longer kills a fountain, unlike oscraft: its health wrapped negative.
- The game's data packs are fetched per game instead of being compiled into the wasm: a player downloads only the game played.
- The 24 bota heroes get new skeletons in the packer: the binds in their files cannot be recovered.
- Bots walk around standing towers, and one between two lane points keeps its direction: they stood behind their own towers.
- A hero that is casting no longer drops the cast for its own automatic attack; oscraft has no such check.
- A hero that comes back from death has its attribute bonuses again; in oscraft, and here until this day, it kept bare health and no attribute damage or mana for the rest of the match.
- The score shows hero kills; the engine's kill count, which includes creeps and is hashed, stays as it is.
- A page that draws slowly still runs every tick (up to 5 s of them per frame): Bevy's 0.25 s limit made a slow host slow the match for everyone.
- What the host refuses in the living world travels in the tick stream until it is acknowledged: a refusal lost on a bad link left a guest with a change that never happened.
- Kaggle page checks retry a missing WebGPU adapter and report machine faults apart from failures: a machine fault looked like a failed commit.
- Live bots stay out of a tower's reach until two of their own creeps are inside it, and hold behind their wave: they walked into towers alone and died.
- Trees that stand over a lane point are felled in a live match: creeps got stuck on them.
- In a live match the creeps of the Sentinel side follow the same rule tables as the other side's (`waves::ruled_kind` drops their name prefix): oscraft's lists name only the other side's, so turn rate, aggro and last hits differed between the sides.
- The host skips a bot order that repeats what the unit already carries: repeated orders were most of the match traffic.
- A dig throws its sand further out and the damp sand it uncovers stands steeper (145 mm per cell, was 66): the sand slid back and no pit grew deeper than a hand.
- A bucket of water puts out 1.5 m around it, was 0.9: a burning log stayed alight at both ends.
- A live match is compared by a hash over 8-byte words without the path-field arrays; oscraft's byte hash took 43 of every 62 ms on a 2 GHz core, and is kept for its recordings.
- The game blends its ground on the GPU; painting 31 million texels on the CPU held the page for over 20 s at Start. The board and minimap keep a small painted picture.
- Dead units' slots are used again in a live match: oscraft never did, so spawning stopped after about 17 minutes and no match could be won.
- A player who drops has 5 minutes to return before the gold is shared or the side loses; oscraft did both at once, so a reload on a slow link lost the match.
- A hero in Primal Split has not died in a live match: in oscraft it spent an aegis, gave a bounty and started a respawn.
- The shell orders a cast once, when it is in range, instead of repeating it for 10 s: a refused cast made the hero walk to the target.
- The page state the checks read is published every 100 ms instead of every frame.
- The tools in the hand are drawn after the picture the water refracts, and nearer to the eye: their outline showed in the water, and the water cut them.
- Both packs hold the two worn forms the rules name, `terrorblade_demon_form` and `troll_warlord_melee_form` (decided by the orchestrating session, 2026-12-23): without them Metamorphosis and Berserker's Rage gave their numbers but the hero never changed kind. They reuse the hero's model, because no model of the forms exists, and the demon's missile speed (900) is chosen, not sourced. oscraft holds the same forms since its afd41f3f.
- A range bonus survives a change of kind and ends without a debt: `morph` reset the range, so when the timed bonus ended the hero was left with less than its own range.
- A click keeps the modifier keys that were down when the button went down: Alt let go in the frame of the click turned a ping into a plain click, and Shift a queued order into an immediate one.
- Boots, Yasha and Wind Lace do not add up with a second of their kind, as 6.88g says: the engine added every item's speed.
- Heat crosses a cut only where the two pieces lie within 300 mm: a burning stump warmed its trunk wherever it lay.
- `bevy_ui_render` is vendored and writes only what changed: it rebuilt every vertex each frame.
- A guest that asks for the match before the host has opened it is ignored instead of refused: a slow host reported an error for a harmless early question.
- An ability without a charge left shows the time to its next charge: it looked ready and the cast was refused.
