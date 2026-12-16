#!/usr/bin/env python3
import json
import sys

import numpy as np
from PIL import Image

SKY_FRACTION = 0.30
GROUND_BAR = 8.0


def load(path, size=None):
    img = Image.open(path).convert("RGB")
    if size is not None and img.size != size:
        img = img.resize(size, Image.BILINEAR)
    return np.asarray(img).astype(np.float32)


def rect_mask(h, w, rects):
    mask = np.zeros((h, w), bool)
    for x0, y0, x1, y1 in rects:
        mask[max(0, y0):min(h, y1), max(0, x0):min(w, x1)] = True
    return mask


def main():
    bevy, spoint, masks_path, out = sys.argv[1:5]
    overlay = sys.argv[5] if len(sys.argv) > 5 else None
    masks = json.load(open(masks_path))
    ref = load(spoint)
    ours = load(bevy, (ref.shape[1], ref.shape[0]))
    h, w, _ = ref.shape
    sky = np.zeros((h, w), bool)
    sky[: int(SKY_FRACTION * h)] = True
    ground = ~sky
    hud = rect_mask(h, w, masks["hud"])
    sprite = rect_mask(h, w, masks["sprite"])
    diff = np.abs(ours - ref).mean(axis=2)
    raw_ground = float(diff[ground].mean())
    masked_ground = float(diff[ground & ~hud & ~sprite].mean())
    hud_only = float(diff[ground & hud & ~sprite].mean()) if (ground & hud).any() else 0.0
    sprite_only = float(diff[ground & sprite].mean()) if (ground & sprite).any() else 0.0
    result = {
        "ground_raw": round(raw_ground, 3),
        "ground_masked": round(masked_ground, 3),
        "ground_masked_pixels": int((ground & ~hud & ~sprite).sum()),
        "hud_region_error": round(hud_only, 3),
        "sprite_region_error": round(sprite_only, 3),
        "gate": GROUND_BAR,
        "masked_pass": masked_ground <= GROUND_BAR,
    }
    json.dump(result, open(out, "w"), indent=1)
    print("PLANET_MASKED", json.dumps(result))
    if overlay:
        vis = ref.copy().astype(np.uint8)
        vis[hud | sprite] = (vis[hud | sprite] * 0.3 + np.array([255, 0, 255]) * 0.7).astype(np.uint8)
        Image.fromarray(vis).save(overlay)


if __name__ == "__main__":
    main()
