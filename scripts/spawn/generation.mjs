import { existsSync, readFileSync, readdirSync } from "node:fs";
import { basename, join } from "node:path";

const text = (path) => (existsSync(path) ? readFileSync(path, "utf8") : "");
const folders = (path) => (existsSync(path) ? readdirSync(path, { withFileTypes: true }).filter((e) => e.isDirectory()).map((e) => e.name) : []);

export function generationOf(game) {
  const config = text(join(game, "world.config.yaml"));
  if (existsSync(join(game, "world.yml")) || /^engine:\s*(\{[^}]*\bcore\s*:|(\n[ \t]+.*|\n[ \t]*#.*|\n)*\n[ \t]+core\s*:)/m.test(config)) return 7;
  if (/^semver:\s*["']?6\./m.test(text(join(game, ".spawn/engine.yaml")))) return 6;
  if (config && (existsSync(join(game, "templates")) || folders(join(game, "places")).some((place) => existsSync(join(game, "places", place, "config.yaml")) || existsSync(join(game, "places", place, "cells"))))) return 6;
  throw new Error(`${basename(game)} is not a Spawn game: it has neither world.yml or engine.core of Spawn 7, nor world.config.yaml with places or templates of Spawn 6`);
}
