# Item 2: bevy's playable web game (the S6 cutover blocker)

Queue item 2 (specs/queue/bevy.md) asks for the app shell, render, input and controls, lobby and HUD with fill-with-bots and host-only bot-seat removal, and wireweave networking, as one playable web build that replaces wasm-rts and wasm-duel. The S6 cutover (specs/oscraft-on-bevy.md item 8) waits on it.

## What exists (native, tested)

| part | where | status |
| --- | --- | --- |
| lobby seats: claim, fill with bots, remove bot (host only), start, encode and adopt | src/shell/lobby.rs | written; unit tests for fill and host-only removal |
| bot seats synced into the engine's bots | src/shell/bots_link.rs | written |
| HUD: fill and remove buttons, start button, lobby and match text | src/shell/hud.rs | written, native Bevy UI |
| selection and move orders as pure functions | src/shell/controls.rs | written; unit tests |
| shell plugin wiring and the seam to the engine | src/shell/plugin.rs, seam.rs, mod.rs | written |
| rules bridge for the host | src/shell/rules.rs | written |
| frame codec and transport | src/net/frames.rs, transport.rs | written; S2' two-client witness passes over wireweave (d6ae9ad) |
| wireweave web client (data sessions, relay, auth) | web/bridge/bridge.js, web/vendor/wireweave | used by the bridge page; the witness runs through it |

## What is missing for a playable web game

1. A wasm entry crate that links the shell plugins, the render path and the wireweave transport. Today wasm-rts (rendering only) and wasm-duel (sim and bridge, no shell UI) are separate.
2. Render: the map and units drawn from the engine's view. wasm-rts/src/rts_scene.rs draws the RTS scene; it has no unit selection overlay.
3. Input: mouse and keyboard wired to controls.rs (select, move orders, camera). The pure functions exist; nothing calls them from a browser event yet.
4. Lobby and HUD in the browser: the native HUD (hud.rs) is Bevy UI and has not been built for wasm.
5. Fill and remove bots from the browser lobby, with the host-only rule enforced by lobby.rs on the host side.
6. A witness that drives the page: host and clients through the lobby (fill, remove, start), then a short match with orders, with the state hashes agreeing.

## Order of work

1 and 2 first (the entry crate and the render path), then 3 and 4 (input and UI), then 5 (lobby actions), then the page witness (6). Each step should end with a gated build and a push, not a single large change. The S6 cutover needs all six.

## Status (2026-12-04)

Nothing in the list above has been built as a web game yet. The native shell modules are tested, and the transport is witnessed by the two-client fan-out. The gate windows for this item must use scripts/gate-queue.sh, which refuses a window before it queues when the script is missing or has a syntax error, when its label is already queued or running, or when a bridge window would be refused at run time.
