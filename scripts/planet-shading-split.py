#!/usr/bin/env python3
import json
import sys

import numpy as np
from PIL import Image

SKY_FRACTION = 0.30


def load(path, size=None):
    img = Image.open(path).convert("RGB")
    if size is not None and img.size != size:
        img = img.resize(size, Image.BILINEAR)
    return np.asarray(img).astype(np.float64)


def rect_mask(h, w, rects):
    mask = np.zeros((h, w), bool)
    for x0, y0, x1, y1 in rects:
        mask[max(0, y0):min(h, y1), max(0, x0):min(w, x1)] = True
    return mask


def main():
    bevy, spoint, masks_path, out = sys.argv[1:5]
    masks = json.load(open(masks_path))
    ref = load(spoint)
    ours = load(bevy, (ref.shape[1], ref.shape[0]))
    h, w, _ = ref.shape
    ground = np.ones((h, w), bool)
    ground[: int(SKY_FRACTION * h)] = False
    ground &= ~rect_mask(h, w, masks["hud"]) & ~rect_mask(h, w, masks["sprite"])
    a = ours[ground]
    b = ref[ground]
    colour_offset = (a - b).mean(axis=0)
    gain = np.array([np.polyfit(b[:, c], a[:, c], 1)[0] for c in range(3)])
    fit = np.array([np.polyfit(b[:, c], a[:, c], 1) for c in range(3)])
    fitted = np.stack([b[:, c] * fit[c][0] + fit[c][1] for c in range(3)], axis=1)
    affine_mae = float(np.abs(a - fitted).mean())
    raw_mae = float(np.abs(a - b).mean())
    la = a.mean(axis=1)
    lb = b.mean(axis=1)
    correlation = float(np.corrcoef(la, lb)[0, 1])
    result = {
        "pixels": int(ground.sum()),
        "raw_mae": round(raw_mae, 3),
        "mean_bevy_rgb": [round(v, 2) for v in a.mean(axis=0)],
        "mean_spoint_rgb": [round(v, 2) for v in b.mean(axis=0)],
        "colour_offset_rgb": [round(v, 2) for v in colour_offset],
        "channel_gain": [round(v, 3) for v in gain],
        "luma_correlation": round(correlation, 4),
        "mae_after_per_channel_gain_offset": round(affine_mae, 3),
        "structure_share_of_error": round(affine_mae / raw_mae, 3),
    }
    json.dump(result, open(out, "w"), indent=1)
    print("SHADING_SPLIT", json.dumps(result))


if __name__ == "__main__":
    main()
