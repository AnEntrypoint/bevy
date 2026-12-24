export const player = {
  behavior: ["scripts/walk.js"],
  feetPosition: { x: 0, y: 1, z: 6 },
  primitive: { kind: "capsule", radius: 0.35, height: 1.7 },
  physics: { body: "character" },
  tags: ["player"],
};
