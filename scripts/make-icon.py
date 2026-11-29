#!/usr/bin/env python3
"""Draws proji's app icon. Standard library only. No downloads.

    python3 -I scripts/make-icon.py [OUT]

OUT defaults to assets/icon.png beside this script's folder. It writes a
1024x1024 RGB PNG: a white tree mark (three rows, each a status dot and a
bar, each further in) on the theme's primary indigo (#4f55c8). The art is full-bleed:
macOS cuts its own rounded squircle from the square PNG, so the glyph
keeps a wide margin from every edge instead of drawing a rounded rect.
The shapes are our own drawing. They copy no Linear, Jira or Atlassian
artwork.

The bytes are deterministic: fixed geometry, fixed colors, 2x2
supersampling with a fixed sample pattern, zlib level 9, filter type 0 on
every row, and no ancillary chunks (no time, text or ICC chunk).
"""
import os
import struct
import sys
import zlib

SIZE = 1024
SS = 2
WORK = SIZE * SS

BG = (0x4F, 0x55, 0xC8)
FG = (0xFF, 0xFF, 0xFF)

# Glyph: three rows, each a dot and a bar, each further in (a tree: parent, child, grandchild).
# Full-bleed art: macOS cuts the system squircle mask from the square PNG
# itself, so the glyph keeps a wide margin from every edge instead of
# drawing its own rounded rect.
DOTS = [(266, 332, 54), (376, 512, 54), (486, 692, 54)]
BARS = [
    (370, 284, 812, 380),
    (480, 464, 812, 560),
    (590, 644, 812, 740),
]
BAR_R = 48

# Glyph bounding box, for the early-out below.
GBOX = (208, 274, 816, 750)


def rbox_sdf(px, py, x0, y0, x1, y1, r):
    """Signed distance to a rounded box. Negative inside."""
    cx = (x0 + x1) * 0.5
    cy = (y0 + y1) * 0.5
    hx = (x1 - x0) * 0.5 - r
    hy = (y1 - y0) * 0.5 - r
    dx = abs(px - cx) - hx
    dy = abs(py - cy) - hy
    ax = dx if dx > 0 else 0
    ay = dy if dy > 0 else 0
    return (ax * ax + ay * ay) ** 0.5 + min(max(dx, dy), 0) - r


def glyph_sdf(px, py):
    """Signed distance to the white mark. Negative inside."""
    if not (GBOX[0] <= px <= GBOX[2] and GBOX[1] <= py <= GBOX[3]):
        return 1e9
    best = min(((px - x) ** 2 + (py - y) ** 2) ** 0.5 - r for (x, y, r) in DOTS)
    for (x0, y0, x1, y1) in BARS:
        d = rbox_sdf(px, py, x0, y0, x1, y1, BAR_R)
        if d < best:
            best = d
    return best


def cover(v):
    if v <= -0.5:
        return 1.0
    if v >= 0.5:
        return 0.0
    return 0.5 - v


def render():
    rows = bytearray()
    for y in range(SIZE):
        row = bytearray()
        for x in range(SIZE):
            g = 0.0
            for sy in range(SS):
                py = (y * SS + sy + 0.5) / SS
                for sx in range(SS):
                    px = (x * SS + sx + 0.5) / SS
                    gd = glyph_sdf(px, py)
                    if gd < 0.5:
                        g += cover(gd)
            g /= SS * SS
            r = BG[0] + (FG[0] - BG[0]) * g
            gg = BG[1] + (FG[1] - BG[1]) * g
            b = BG[2] + (FG[2] - BG[2]) * g
            row += bytes((int(r + 0.5), int(gg + 0.5), int(b + 0.5)))
        rows += b"\x00" + row
    return bytes(rows)


def chunk(kind, data):
    out = struct.pack(">I", len(data)) + kind + data
    return out + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)


def png(pixels):
    ihdr = struct.pack(">IIBBBBB", SIZE, SIZE, 8, 2, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(pixels, 9))
        + chunk(b"IEND", b"")
    )


def main():
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(root, "assets", "icon.png")
    if len(sys.argv) > 2:
        print("usage: make-icon.py [OUT]", file=sys.stderr)
        return 2
    data = png(render())
    with open(out, "wb") as handle:
        handle.write(data)
    print(f"wrote {out} ({len(data)} bytes)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
