export function musicOf(world) {
  const row = world.root;
  const at = () => world.now();
  return {
    play(ref, { fade, loop = true, layer = "main", volume = 1 } = {}) {
      const old = row.data.music?.layers?.[layer];
      if (old?.ref === ref && old.loop === loop && old.volume === volume) return;
      world.setPath(row, `music.layers.${layer}`, { ref, loop, volume, fade: fade ?? (old ? 0.8 : 0), at: old?.ref === ref ? old.at : at() });
    },
    crossfade(ref, ms) { this.play(ref, ms === undefined ? {} : { fade: ms / 1000 }); },
    stop({ fade = 0.8, layer } = {}) {
      const layers = row.data.music?.layers;
      if (!layers) return;
      world.setPath(row, "music.fade", fade);
      for (const name of layer === undefined ? Object.keys(layers) : [layer]) if (layers[name]) world.setPath(row, `music.layers.${name}`, undefined);
    },
    duck(gain, { duration = 1 } = {}) { world.setPath(row, "music.duck", { gain, duration, at: at() }); },
    now() {
      const layers = row.data.music?.layers ?? {}, names = Object.keys(layers);
      if (names.length === 0) return null;
      const list = names.map((layer) => ({ ref: layers[layer].ref, layer, positionMs: at() - layers[layer].at, since: layers[layer].at }));
      return { ...(list.find((l) => l.layer === "main") ?? list[0]), layers: list };
    },
  };
}
