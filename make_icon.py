import math
import struct
from pathlib import Path

OUT = Path(__file__).resolve().parent / "web" / "icon.ico"


def pixel(x, y, n):
    acc = [0.0, 0.0, 0.0, 0.0]
    ss = 4
    for sy in range(ss):
        for sx in range(ss):
            u = (x + (sx + 0.5) / ss) / n
            v = (y + (sy + 0.5) / ss) / n
            c = sample(u, v)
            a = c[3]
            for i in range(3):
                acc[i] += c[i] * a
            acc[3] += a
    a = acc[3] / (ss * ss)
    if acc[3] == 0:
        return (0, 0, 0, 0)
    return tuple(int(acc[i] / acc[3]) for i in range(3)) + (int(a * 255),)


def sample(u, v):
    dx, dy = u - 0.5, v - 0.5
    r = math.hypot(dx, dy)
    if r > 0.48:
        return (0, 0, 0, 0)
    col = (14, 42, 59, 1)
    wave = 0.62 + 0.03 * math.sin(u * math.pi * 4)
    if v > wave:
        col = (31, 90, 112, 1)
    fx, fy = 0.5, 0.45
    if abs(u - fx) < 0.025 and 0.12 < v < 0.3:
        col = (233, 180, 76, 1)
    e = ((u - fx) / 0.13) ** 2 + ((v - fy) / 0.2) ** 2
    if e < 1:
        col = (233, 180, 76, 1) if v < fy else (230, 238, 242, 1)
    rr = math.hypot((u - 0.5) / 1.0, (v - 0.66) / 0.35)
    if 0.27 < rr < 0.30 and v > 0.6:
        col = (79, 179, 201, 1)
    return col


def png_less_bmp(n):
    rows = []
    for y in range(n - 1, -1, -1):
        row = b""
        for x in range(n):
            r, g, b, a = pixel(x, y, n)
            row += bytes((b, g, r, a))
        rows.append(row)
    header = struct.pack("<IiiHHIIiiII", 40, n, n * 2, 1, 32, 0, 0, 0, 0, 0, 0)
    mask = b"\x00" * (((n + 31) // 32) * 4 * n)
    return header + b"".join(rows) + mask


def main():
    sizes = [16, 24, 32, 48, 64, 128, 256]
    images = [png_less_bmp(s) for s in sizes]
    out = struct.pack("<HHH", 0, 1, len(sizes))
    offset = 6 + 16 * len(sizes)
    for s, img in zip(sizes, images):
        out += struct.pack("<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(img), offset)
        offset += len(img)
    OUT.write_bytes(out + b"".join(images))
    print(OUT)


if __name__ == "__main__":
    main()
