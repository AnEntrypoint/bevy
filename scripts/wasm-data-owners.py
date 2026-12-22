import os
import sys

wasm = open(sys.argv[1], "rb").read()
roots = sys.argv[2:]
PROBE = 48
MIN_BYTES = 2048


def leb(data, at):
    value = shift = 0
    while True:
        byte = data[at]
        at += 1
        value |= (byte & 0x7F) << shift
        if byte < 0x80:
            return value, at
        shift += 7


def data_section(data):
    at = 8
    while at < len(data):
        kind = data[at]
        size, at = leb(data, at + 1)
        if kind == 11:
            return at, at + size
        at += size
    raise SystemExit("no data section")


start, end = data_section(wasm)
section = wasm[start:end]
owned = []
for root in roots:
    for folder, folders, names in os.walk(root):
        folders[:] = [name for name in folders if name not in ("target", ".git", "node_modules", "runs")]
        for name in names:
            path = os.path.join(folder, name)
            try:
                size = os.path.getsize(path)
            except OSError:
                continue
            if size < MIN_BYTES or size > len(section):
                continue
            content = open(path, "rb").read()
            middle = len(content) // 2
            found = section.find(content[middle:middle + PROBE])
            if found < 0:
                continue
            at = section.find(content)
            if at >= 0:
                owned.append((at, at + size, path))
owned.sort(key=lambda item: item[0] - item[1])
taken = bytearray(len(section))
total = 0
for at, stop, path in owned:
    if any(taken[at:stop:997]):
        continue
    taken[at:stop] = b"\x01" * (stop - at)
    total += stop - at
    print(f"{stop - at:>10}  {path}")
print(f"{len(section):>10}  data section")
print(f"{total:>10}  attributed to files")
gaps = []
at = 0
while at < len(section):
    if taken[at]:
        following = taken.find(b"\x00", at)
        at = len(section) if following < 0 else following
        continue
    stop = taken.find(b"\x01", at)
    stop = len(section) if stop < 0 else stop
    gaps.append((stop - at, at, stop))
    at = stop
for size, at, stop in sorted(gaps, reverse=True)[:12]:
    piece = section[at:stop]
    zeros = piece.count(0) / max(1, size)
    text = sum(32 <= byte < 127 for byte in piece[:: max(1, size // 20000)]) / max(1, len(piece[:: max(1, size // 20000)]))
    print(f"gap {size:>10} at {at} zero bytes {zeros:.2f} printable {text:.2f}")
