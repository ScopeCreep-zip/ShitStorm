#!/usr/bin/env python3
"""Build the station's sky icons (assets/sky/*.png) and their manifest.

Station-original pixel art in the WeatherSTAR 4000 raster manner: flat
fills, a one-cell dark outline, three-tone shading (light top-left edge,
base, dark bottom-right edge), no anti-aliasing. Each icon is drawn on a
24x24 cell grid and written at 48 px (2x) and 96 px (4x) by whole-cell
enlargement, so both sizes are the same drawing.

Offline and stdlib only; the output is byte-for-byte reproducible:

    python3 assets/sky/build-sky-icons.py
"""

import hashlib
import json
import os
import struct
import zlib

GRID = 24
SIZES = (48, 96)
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))

OUTLINE = (16, 24, 40)
CLOUD = ((248, 250, 252), (204, 212, 224), (140, 152, 172))
GREY_CLOUD = ((176, 186, 200), (128, 140, 160), (84, 96, 118))
DARK_CLOUD = ((120, 130, 150), (82, 92, 112), (52, 60, 78))
SUN = ((255, 236, 120), (255, 200, 48), (220, 132, 20))
RAIN = ((150, 200, 255), (72, 140, 240), (40, 88, 190))
AMBER = ((255, 206, 96), (240, 160, 32), (190, 110, 16))
RED = ((255, 120, 110), (214, 48, 48), (140, 24, 24))
BOLT = ((255, 250, 180), (255, 228, 64), (210, 160, 20))
FOG = ((255, 255, 255), (226, 232, 240), (182, 192, 208))
WIND = ((230, 236, 244), (176, 188, 204), (120, 132, 150))


def disc(cx, cy, r):
    return {
        (x, y)
        for x in range(GRID)
        for y in range(GRID)
        if (x + 0.5 - cx) ** 2 + (y + 0.5 - cy) ** 2 <= r * r
    }


def rect(x0, y0, x1, y1):
    return {(x, y) for x in range(x0, x1) for y in range(y0, y1)}


def cloud(dx=0, dy=0):
    """A cumulus: three lobes on a flat base."""
    shape = disc(8 + dx, 12 + dy, 4.2) | disc(13 + dx, 9.5 + dy, 5.2) | disc(17.5 + dx, 12.5 + dy, 3.8)
    shape |= rect(6 + dx, 12 + dy, 20 + dx, 16 + dy)
    return {(x, y) for x, y in shape if 0 <= x < GRID and 0 <= y < GRID}


def sun(cx, cy, r):
    body = disc(cx, cy, r)
    rays = set()
    for ox, oy in ((0, -1), (0, 1), (-1, 0), (1, 0), (-1, -1), (1, 1), (-1, 1), (1, -1)):
        reach = r + 2.6 if ox == 0 or oy == 0 else r + 1.6
        x = int(cx + ox * reach)
        y = int(cy + oy * reach)
        rays |= {(x, y), (x - (ox == 0), y - (oy == 0))}
    return body, {(x, y) for x, y in rays if 0 <= x < GRID and 0 <= y < GRID}


class Canvas:
    def __init__(self):
        self.cells = {}

    def shaded(self, shape, tones, outline=True):
        """Fill `shape` in three tones and ring it with the outline."""
        light, base, dark = tones
        if outline:
            ring = {
                (x + ox, y + oy)
                for x, y in shape
                for ox in (-1, 0, 1)
                for oy in (-1, 0, 1)
                if (x + ox, y + oy) not in shape
            }
            for cell in ring:
                if 0 <= cell[0] < GRID and 0 <= cell[1] < GRID:
                    self.cells[cell] = OUTLINE
        for x, y in shape:
            if (x + 1, y + 1) not in shape or (x, y + 1) not in shape:
                tone = dark
            elif (x - 1, y - 1) not in shape or (x, y - 1) not in shape:
                tone = light
            else:
                tone = base
            self.cells[(x, y)] = tone

    def band(self, shape, rows, tones):
        """Recolour the rows `rows` of an already shaded shape."""
        light, base, dark = tones
        for x, y in shape:
            if y in rows:
                edge = (x + 1, y) not in shape
                self.cells[(x, y)] = dark if edge or y == max(rows) else (light if y == min(rows) else base)

    def png(self, size):
        scale = size // GRID
        raw = bytearray()
        for py in range(size):
            raw.append(0)
            for px in range(size):
                cell = self.cells.get((px // scale, py // scale))
                raw.extend((*cell, 255) if cell else (0, 0, 0, 0))
        header = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)

        def chunk(kind, data):
            body = kind + data
            return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

        return (
            b"\x89PNG\r\n\x1a\n"
            + chunk(b"IHDR", header)
            + chunk(b"IDAT", zlib.compress(bytes(raw), 9))
            + chunk(b"IEND", b"")
        )


def drops(canvas, columns, top, tones, length=3):
    for x in columns:
        streak = {(x - i // 2, top + i) for i in range(length)}
        canvas.shaded(streak, tones)


def calm():
    c = Canvas()
    body, rays = sun(12, 12, 5.5)
    c.shaded(rays, SUN)
    c.shaded(body, SUN)
    return c


def clearing():
    c = Canvas()
    body, rays = sun(15, 8, 4.5)
    c.shaded(rays, SUN)
    c.shaded(body, SUN)
    c.shaded(cloud(-3, 4), CLOUD)
    return c


def disturbance():
    c = Canvas()
    shape = cloud(0, -2)
    c.shaded(shape, GREY_CLOUD)
    for y, x0, x1 in ((17, 4, 15), (19, 9, 21), (21, 3, 12)):
        c.shaded(rect(x0, y, x1, y + 1), WIND)
    return c


def showers():
    c = Canvas()
    c.shaded(cloud(0, -2), CLOUD)
    drops(c, (8, 13, 18), 16, RAIN)
    return c


def watch():
    c = Canvas()
    shape = cloud(0, -1)
    c.shaded(shape, CLOUD)
    c.band(shape, range(12, 15), AMBER)
    drops(c, (9, 16), 18, RAIN, 2)
    return c


def warning():
    c = Canvas()
    shape = cloud(0, -1)
    c.shaded(shape, GREY_CLOUD)
    c.band(shape, range(11, 15), RED)
    drops(c, (7, 12, 17), 17, RAIN)
    return c


def storm():
    c = Canvas()
    c.shaded(cloud(0, -3), DARK_CLOUD)
    bolt = {
        (14, 11), (13, 11), (13, 12), (12, 12), (12, 13), (11, 13), (11, 14),
        (12, 14), (13, 14), (14, 14), (13, 15), (13, 16), (12, 16), (12, 17),
        (11, 18), (11, 19), (10, 20),
    }
    c.shaded(bolt, BOLT)
    drops(c, (7, 17), 15, RAIN)
    return c


def fog():
    """Low visibility: thin, broken, staggered haze lines and no sun or
    cloud, so it never reads as the calm sky."""
    c = Canvas()
    rows = (
        (5, ((5, 19),)),
        (9, ((2, 10), (13, 22))),
        (13, ((4, 15), (17, 21))),
        (17, ((2, 7), (9, 20))),
    )
    for y, spans in rows:
        for x0, x1 in spans:
            c.shaded(rect(x0, y, x1, y + 1), FOG)
    return c


ICONS = {
    "calm": (calm, "Sun alone: no new reports or no widespread harm established."),
    "clearing": (clearing, "Sun breaking past a cloud: same-event evidence of recovery."),
    "disturbance": (disturbance, "Grey cloud with wind streaks: research or advisories on the horizon."),
    "showers": (showers, "Cloud with rain: observed, scoped incidents."),
    "watch": (watch, "Cloud with an amber band and light rain: a watch."),
    "warning": (warning, "Grey cloud with a red band and rain: a warning."),
    "storm": (storm, "Dark cloud with a lightning bolt: severe, where the severe gate is met."),
    "fog": (fog, "Broken grey bars: visibility poor, not enough current evidence."),
}


def main():
    manifest = []
    for name, (draw, meaning) in ICONS.items():
        canvas = draw()
        for size in SIZES:
            data = canvas.png(size)
            rel = f"assets/sky/sky-{name}-{size}.png"
            with open(os.path.join(ROOT, rel), "wb") as out:
                out.write(data)
            manifest.append(
                {
                    "id": f"sky.{name}.{size}",
                    "category": "sky",
                    "path": rel,
                    "sha256": hashlib.sha256(data).hexdigest(),
                    "width": size,
                    "height": size,
                    "license": "station original",
                    "author": "PacketWeather",
                    "build": "assets/sky/build-sky-icons.py (offline; stdlib Python)",
                    "meaning": meaning,
                }
            )
    with open(os.path.join(HERE, "manifest.json"), "w") as out:
        json.dump(manifest, out, indent=2)
        out.write("\n")


if __name__ == "__main__":
    main()
