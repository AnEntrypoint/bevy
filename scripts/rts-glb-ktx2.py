import json, struct, sys
for path in sys.argv[1:]:
    b = open(path, 'rb').read()
    n = struct.unpack('<I', b[12:16])[0]
    j = json.loads(b[20:20 + n])
    bin_off = 20 + n + 8
    for i, img in enumerate(j.get('images', [])):
        if 'bufferView' not in img:
            print(path, i, 'uri', img.get('uri')); continue
        bv = j['bufferViews'][img['bufferView']]
        off = bin_off + bv.get('byteOffset', 0)
        head = b[off:off + 48]
        vk = struct.unpack('<I', head[12:16])[0]
        w, h = struct.unpack('<II', head[20:28])
        print(path, 'image', i, img.get('mimeType'), 'vkFormat', vk, 'size', w, h, 'bytes', bv['byteLength'])
