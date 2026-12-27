#!/usr/bin/env python3
"""Generate the app icons (no third-party libraries needed).

Run from the repository root:  python3 scripts/make_icons.py
"""
import math
import os
import struct
import zlib

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "src-tauri", "icons")


def chunk(kind, data):
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)


def write_png(path, width, height, rgba):
    raw = bytearray()
    stride = width * 4
    for y in range(height):
        raw.append(0)
        raw.extend(rgba[y * stride:(y + 1) * stride])
    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(bytes(raw), 9))
    png += chunk(b"IEND", b"")
    with open(path, "wb") as f:
        f.write(png)
    return png


def blend(dst, src, alpha):
    return tuple(int(round(d + (s - d) * alpha)) for d, s in zip(dst, src))


def icon_pixels(size):
    """Draw the icon at `size` x `size` with 3x3 supersampling."""
    ss = 3 if size <= 128 else 2
    n = size * ss
    pixels = [(0, 0, 0, 0)] * (n * n)
    radius = 0.22  # rounded-square corner radius as a fraction of the size

    def rounded_rect(x, y, inset, r):
        cx = min(max(x, inset + r), 1 - inset - r)
        cy = min(max(y, inset + r), 1 - inset - r)
        return math.hypot(x - cx, y - cy) <= r

    def seg_dist(px, py, ax, ay, bx, by):
        vx, vy = bx - ax, by - ay
        t = max(0.0, min(1.0, ((px - ax) * vx + (py - ay) * vy) / (vx * vx + vy * vy)))
        return math.hypot(px - (ax + vx * t), py - (ay + vy * t))

    for j in range(n):
        y = (j + 0.5) / n
        for i in range(n):
            x = (i + 0.5) / n
            if not rounded_rect(x, y, 0.03, radius):
                continue
            # background gradient: deep navy -> violet
            t = max(0.0, min(1.0, (x * 0.45 + y * 0.75)))
            bg = (int(10 + 38 * t), int(17 + 16 * t), int(38 + 74 * t))
            col = bg
            # soft glow behind the ring
            d_center = math.hypot(x - 0.5, y - 0.52)
            glow = max(0.0, 1.0 - d_center / 0.46) ** 2
            col = blend(col, (124, 108, 240), 0.35 * glow)
            # ring
            ring = abs(d_center - 0.27) <= 0.045
            if ring:
                col = blend(col, (214, 224, 255), 0.95)
            # crosshair ticks
            tick = 0.055
            if (abs(x - 0.5) <= tick / 2 and 0.06 <= y <= 0.2) or (abs(x - 0.5) <= tick / 2 and 0.84 <= y <= 0.98):
                col = blend(col, (56, 189, 248), 0.95)
            if (abs(y - 0.52) <= tick / 2 and 0.06 <= x <= 0.2) or (abs(y - 0.52) <= tick / 2 and 0.8 <= x <= 0.94):
                col = blend(col, (56, 189, 248), 0.95)
            # centre dot
            if d_center <= 0.07:
                col = blend(col, (255, 255, 255), 0.98)
            if d_center <= 0.035:
                col = blend(col, (124, 108, 240), 1.0)
            # orange "!" badge in the top-right corner
            bx, by = 0.74, 0.27
            d_badge = math.hypot(x - bx, y - by)
            if d_badge <= 0.17:
                col = blend(col, (13, 20, 38), 1.0)
            if d_badge <= 0.17 and d_badge >= 0.145:
                col = blend(col, (251, 146, 60), 1.0)
            bar = abs(x - bx) <= 0.026 and seg_dist(x, y, bx, 0.17, bx, 0.31) <= 0.03
            dot = math.hypot(x - bx, y - 0.355) <= 0.03
            if bar or dot:
                col = blend(col, (255, 170, 70), 1.0)
            pixels[j * n + i] = (col[0], col[1], col[2], 255)

    # Downsample by averaging supersampled pixels.
    out = bytearray(size * size * 4)
    for j in range(size):
        for i in range(size):
            r = g = b = a = 0
            for dy in range(ss):
                for dx in range(ss):
                    pr, pg, pb, pa = pixels[(j * ss + dy) * n + (i * ss + dx)]
                    r += pr * pa
                    g += pg * pa
                    b += pb * pa
                    a += pa
            if a:
                out[(j * size + i) * 4:(j * size + i) * 4 + 4] = bytes((r // a, g // a, b // a, a // (ss * ss)))
    return out


def main():
    os.makedirs(ROOT, exist_ok=True)
    pngs = {}
    for name, size in [("32x32.png", 32), ("128x128.png", 128), ("128x128@2x.png", 256)]:
        png = write_png(os.path.join(ROOT, name), size, size, icon_pixels(size))
        pngs[size] = png
        print("wrote", name)
    # ICO with 32px and 256px PNG entries (Vista+ format).
    entries = [(32, pngs[32]), (256, pngs[256])]
    header = struct.pack("<HHH", 0, 1, len(entries))
    offset = 6 + 16 * len(entries)
    directory = b""
    data = b""
    for size, png in entries:
        dim = 0 if size >= 256 else size
        directory += struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(png), offset + len(data))
        data += png
    with open(os.path.join(ROOT, "icon.ico"), "wb") as f:
        f.write(header + directory + data)
    print("wrote icon.ico")


if __name__ == "__main__":
    main()
