const side = 0.5 * 2;
export const crate = { primitive: { kind: "box", width: side, height: side, depth: side }, material: { color: "oklch(0.7 0.1 80)", roughness: 0.8 }, physics: { body: "dynamic", mass: 5 }, tags: ["crate"] };
