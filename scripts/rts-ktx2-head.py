import struct, sys
for p in sys.argv[1:]:
    b = open(p, 'rb').read()
    vk, typeSize, w, h, d, layers, faces, levels, scheme = struct.unpack('<IIIIIIIII', b[12:48])
    sgd_off, sgd_len = struct.unpack('<II', b[64:72])
    lvl = struct.unpack('<QQ', b[80:96])
    print(p, 'vkFormat', vk, 'size', w, h, 'levels', levels, 'supercompression', scheme, 'bytes', len(b))
