#!/usr/bin/env python3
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


def mae(a, b, mask):
    return float(np.abs(a[mask] - b[mask]).mean())


def main():
    bevy, spoint, out = sys.argv[1], sys.argv[2], sys.argv[3]
    ref = load(spoint)
    ours = load(bevy, (ref.shape[1], ref.shape[0]))
    if ours.shape != ref.shape:
        raise SystemExit("size mismatch: %s vs %s" % (ours.shape, ref.shape))
    h, w, _ = ref.shape
    sky = np.zeros((h, w), bool)
    sky[: int(SKY_FRACTION * h)] = True
    ground = ~sky
    overall = float(np.abs(ours - ref).mean())
    sky_mae = mae(ours, ref, sky)
    ground_mae = mae(ours, ref, ground)
    gated = ground_mae <= GROUND_BAR
    with open(out, "w") as f:
        f.write("sky_mae %.3f (recorded, not gated)\n" % sky_mae)
        f.write("ground_mae %.3f (gate %.1f) %s\n" % (ground_mae, GROUND_BAR, "PASS" if gated else "FAIL"))
        f.write("units n/a (the planet has no unit layer)\n")
        f.write("overall_mae %.3f\n" % overall)
    print("PLANET_REGIONS sky %.3f ground %.3f %s overall %.3f" % (sky_mae, ground_mae, "PASS" if gated else "FAIL", overall))
    return 0 if gated else 1


if __name__ == "__main__":
    raise SystemExit(main())
