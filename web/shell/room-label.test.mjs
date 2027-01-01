import test from "node:test";
import assert from "node:assert/strict";
import { roomNotes, showRoomError, showTransport } from "./room-label.mjs";

function pageOf(isGame) {
  const nodes = new Map();
  const page = {
    body: { append: (node) => nodes.set(node.id, node) },
    createElement: () => ({ style: {}, setAttribute() {}, remove() { nodes.delete(this.id); } }),
    getElementById: (id) => (id === "spawn-shell" && isGame ? {} : nodes.get(id) ?? null),
  };
  return { page, nodes };
}

test("a plain page shows the transport on the page", () => {
  const { page, nodes } = pageOf(false);
  showTransport(page, "Room: here");
  assert.equal(nodes.get("room-transport").textContent, "Room: here");
});

test("a game's page keeps the transport off its screen and lists it for the menu", (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { page, nodes } = pageOf(true);
  showTransport(page, "Room: here");
  assert.equal(nodes.size, 0);
  showRoomError(page, "no server");
  assert.deepEqual(roomNotes(), ["Room: here", "no server"]);
  assert.equal(nodes.get("room-server-error").textContent, "no server");
  t.mock.timers.tick(8000);
  assert.equal(nodes.size, 0);
  showRoomError(page, "no server");
  assert.equal(nodes.size, 0);
  showRoomError(page, "");
  showTransport(page, "");
  assert.deepEqual(roomNotes(), []);
});
