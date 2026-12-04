import json, sys
import numpy as np
from PIL import Image
img = np.asarray(Image.open(sys.argv[1]).convert('RGB'))
bg = img[0, 0]
diff = np.any(img != bg, axis=2)
print(json.dumps({'w': int(img.shape[1]), 'h': int(img.shape[0]), 'bg': [int(v) for v in bg], 'fraction': round(float(diff.mean()), 4)}))
