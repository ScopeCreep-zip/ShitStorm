#!/usr/bin/env python3
"""Build the station's sky icons (assets/sky/*.png) and their manifest.

Station-original raster art in the WeatherSTAR 4000 manner of the R03
off-air capture: shaded illustrations with no black outline. Clouds are
puffs lit from the upper left in six tones, white to blue-grey; the sun is
a yellow-to-orange disc in a ring of orange rays; rain falls in slanted
blue streaks. Each icon is drawn on a 48-cell grid, every cell one tone of
its material's ramp (no anti-aliasing, crisp edges as on a character
generator), and written at 48 px (1x) and 96 px (2x), so both sizes are
one drawing.

The 96 px icons are also four-frame loops of fixed length (05 allows
animation assets with fixed durations; the 4000 animated its Extended
Forecast icons from February 1991 and its hardware cycled palettes):
rain falls, haze and wind streaks sway, sun rays alternate tones. Frame 0
is `sky-<class>-96.png`; frames 1-3 are `sky-<class>-96-f<n>.png`. Nothing
flashes: lightning is drawn still, and a ray's tone change is a small,
low-contrast step.

Blended icons (`blend-<subject>-<class>-<px>.png`, ids
`blend.<subject>.<class>.<px>`) join the two illustration families of
`assets/selection.json`: a tech subject after a Mosaic original (public
domain; the subjects `products.json` `development_icon` and `layouts.json`
`semantic_styles` bind) redrawn in this style, with its weather over it, so
the weather reads first and the subject underneath. `plain` is the subject
with no weather, for pages that carry no condition. Weather blends loop
like the sky icons; plain subjects are still.

Offline and stdlib only; the output is byte-for-byte reproducible:

    python3 assets/sky/build-sky-icons.py
"""

import hashlib
import json
import math
import os
import struct
import zlib

GRID = 48
FRAMES = 4
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))

# Six-tone ramps, light to dark.
WHITE_CLOUD = ((250, 252, 255), (232, 238, 246), (212, 220, 232), (186, 196, 212), (156, 168, 188), (124, 136, 160))
GREY_CLOUD = ((206, 212, 222), (184, 190, 204), (160, 168, 184), (136, 144, 162), (112, 120, 140), (88, 96, 118))
DARK_CLOUD = ((150, 156, 172), (126, 132, 150), (104, 110, 130), (84, 90, 110), (66, 72, 92), (50, 56, 76))
SUN = ((255, 248, 196), (255, 234, 120), (255, 212, 60), (250, 182, 36), (236, 146, 22), (212, 112, 14))
RAYS = ((255, 214, 64), (248, 172, 32))
RAIN = ((176, 216, 255), (128, 184, 252), (88, 150, 240), (56, 112, 216))
AMBER = ((255, 222, 128), (255, 200, 84), (246, 174, 48), (230, 150, 32), (206, 124, 22), (178, 98, 16))
RED = ((255, 150, 140), (246, 110, 100), (226, 76, 70), (198, 52, 50), (166, 36, 38), (132, 24, 28))
BOLT = ((255, 252, 200), (255, 238, 110), (250, 210, 50), (224, 170, 30))
HAZE = ((236, 240, 246), (214, 220, 230), (190, 198, 212), (164, 174, 192))
WIND = ((226, 232, 242), (196, 204, 218), (164, 174, 192))

PAPER = ((255, 255, 255), (240, 242, 246), (222, 226, 234), (200, 206, 218), (174, 182, 198), (146, 154, 172))
BEIGE = ((246, 240, 226), (230, 222, 204), (212, 202, 182), (190, 178, 158), (164, 152, 132), (136, 124, 106))
SCREEN = ((200, 248, 255), (150, 226, 250), (104, 200, 240), (70, 168, 224), (46, 134, 200), (30, 100, 170))
GREEN = ((180, 240, 170), (130, 220, 120), (84, 196, 80), (52, 166, 56), (34, 132, 40), (22, 98, 28))
INK = ((96, 100, 112), (64, 68, 80), (36, 40, 50))
REDINK = ((246, 96, 88), (214, 52, 48), (170, 28, 30))

VEIL = (120, 130, 150)

LIGHT = (-0.55, -0.65, 0.52)
_norm = math.sqrt(sum(v * v for v in LIGHT))
LIGHT = tuple(v / _norm for v in LIGHT)


def tone(ramp, shade):
    """The ramp tone for `shade` in 0..1 (1 is lit)."""
    index = round((1.0 - max(0.0, min(1.0, shade))) * (len(ramp) - 1))
    return ramp[index]


class Canvas:
    def __init__(self):
        self.cells = {}

    def put(self, x, y, color):
        if 0 <= x < GRID and 0 <= y < GRID:
            self.cells[(x, y)] = color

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


def cloud(c, ramp, dx=0, dy=0, band=None):
    """A cumulus of four lobes on a flat base, each lobe a lit sphere; the
    lobe in front decides a cell's shading. `band` = (top, bottom, ramp)
    recolours those rows, keeping the shading."""
    lobes = (
        (15 + dx, 24 + dy, 8.0),
        (24 + dx, 17 + dy, 10.0),
        (33 + dx, 22 + dy, 8.5),
        (25 + dx, 26 + dy, 8.0),
    )
    base = 31 + dy
    for y in range(GRID):
        for x in range(GRID):
            if y > base:
                continue
            best = None
            for cx, cy, r in lobes:
                ddx, ddy = (x + 0.5 - cx) / r, (y + 0.5 - cy) / r
                d2 = ddx * ddx + ddy * ddy
                if d2 <= 1.0:
                    h = math.sqrt(1.0 - d2)
                    if best is None or h + cy * 0.001 > best[0]:
                        best = (h, ddx, ddy)
            if best is None:
                continue
            h, nx, ny = best
            lit = nx * LIGHT[0] + ny * LIGHT[1] + h * LIGHT[2]
            shade = 0.22 + 0.85 * max(0.0, lit)
            # The flat underside sits in shadow.
            shade -= max(0, y - (base - 4)) * 0.07
            use = ramp
            if band and band[0] <= y <= band[1]:
                use = band[2]
            c.put(x, y, tone(use, shade))


def sun(c, cx, cy, r, frame, rays=12, reach=6.5):
    """Disc lit from the upper left inside a ring of triangular rays that
    end `reach` cells past the disc; the rays alternate two tones and swap
    them each frame."""
    for i in range(rays):
        angle = 2 * math.pi * i / rays
        color = RAYS[(i + frame) % 2]
        for y in range(GRID):
            for x in range(GRID):
                px, py = x + 0.5 - cx, y + 0.5 - cy
                dist = math.hypot(px, py)
                if not (r + 1.0 <= dist <= r + reach):
                    continue
                off = math.atan2(py, px) - angle
                off = (off + math.pi) % (2 * math.pi) - math.pi
                half = 0.20 * (1.0 - (dist - r - 1.0) / (reach - 1.0))
                if abs(off) <= half:
                    c.put(x, y, color)
    for y in range(GRID):
        for x in range(GRID):
            px, py = (x + 0.5 - cx) / r, (y + 0.5 - cy) / r
            d2 = px * px + py * py
            if d2 > 1.0:
                continue
            h = math.sqrt(1.0 - d2)
            lit = px * LIGHT[0] + py * LIGHT[1] + h * LIGHT[2]
            c.put(x, y, tone(SUN, 0.15 + 0.9 * lit))


def rain(c, columns, top, bottom, frame, period=12):
    """Slanted streaks down and to the left, four tones from the head;
    each frame moves them three cells down, so four frames make one period."""
    shift = frame * (period // FRAMES)
    for x0 in columns:
        for start in range(top - period, bottom, period):
            for i in range(7):
                y = start + shift + i
                if not top <= y < bottom:
                    continue
                x = x0 - (y - top) // 2
                color = RAIN[min(i // 2, len(RAIN) - 1)]
                c.put(x, y, color)
                c.put(x + 1, y, color)


SWAY = (0, 1, 2, 1)


def bars(c, rows, ramp, frame):
    """Soft horizontal bars: lighter in the middle, darker at the ends and
    lower edge; rows alternate their sway direction."""
    for n, (y, x0, x1, thick) in enumerate(rows):
        offset = SWAY[frame] * (1 if n % 2 == 0 else -1)
        for t in range(thick):
            for x in range(x0, x1):
                along = (x + 0.5 - x0) / (x1 - x0)
                shade = 1.0 - abs(along - 0.5) * 1.2 - t * 0.25
                c.put(x + offset, y + t, tone(ramp, shade))


def haze_over(c, rows, frame):
    """`bars` of haze that let the subject show through: over a subject
    cell the haze tone is mixed half and half with it, over empty cells it
    is drawn as it is."""
    under = dict(c.cells)
    bars(c, rows, HAZE, frame)
    for key, color in list(c.cells.items()):
        below = under.get(key)
        if below is not None and color != below:
            c.cells[key] = tuple(round((v + b) / 2) for v, b in zip(color, below))


def cloud_at(c, ramp, cx, cy, s, band=None):
    """`cloud`'s four lobes scaled by `s` about (cx, cy), for a blend's
    weather layer; `band` rows are offsets from cy in scaled cells."""
    lobes = ((-9, 2, 8.0), (0, -5, 10.0), (9, 0, 8.5), (1, 4, 8.0))
    lobes = tuple((cx + dx * s, cy + dy * s, r * s) for dx, dy, r in lobes)
    base = cy + 9 * s
    for y in range(GRID):
        for x in range(GRID):
            if y > base:
                continue
            best = None
            for lx, ly, r in lobes:
                ddx, ddy = (x + 0.5 - lx) / r, (y + 0.5 - ly) / r
                d2 = ddx * ddx + ddy * ddy
                if d2 <= 1.0:
                    h = math.sqrt(1.0 - d2)
                    if best is None or h + ly * 0.001 > best[0]:
                        best = (h, ddx, ddy)
            if best is None:
                continue
            h, nx, ny = best
            lit = nx * LIGHT[0] + ny * LIGHT[1] + h * LIGHT[2]
            shade = 0.22 + 0.85 * max(0.0, lit) - max(0, y - (base - 3)) * 0.08
            use = ramp
            if band and cy + band[0] * s <= y <= cy + band[1] * s:
                use = band[2]
            c.put(x, y, tone(use, shade))


def bolt_at(c, top, bottom, x):
    """A still zigzag from `top` down to `bottom`, about column `x`."""
    mid = (top + bottom) // 2
    for (ax, ay), (bx, by) in (((x + 2, top), (x - 2, mid)), ((x + 1, mid), (x - 3, bottom))):
        for y in range(ay, by + 1):
            t = (y - ay) / max(1, by - ay)
            px = round(ax + (bx - ax) * t)
            for w in range(4):
                c.put(px + w, y, BOLT[min(w, len(BOLT) - 1)])
    for px in range(x - 2, x + 3):
        c.put(px, mid, BOLT[1])


# Tech subjects, after the Mosaic originals, drawn in a 32-unit space and
# rasterised onto the grid at any scale with the same lit, outline-free
# shading as the weather.


def page_shape(u, v):
    """A sheet with its top-right corner folded: (material, shade) or None."""
    if not (6 <= u < 26 and 2 <= v < 30):
        return None
    if (u - 19) > (v - 2):
        return None
    if u >= 19 and v < 9 and (u - 19) > (v - 2) - 1.5:
        return (PAPER, 0.35)
    shade = 1.0 - (u - 6) / 20 * 0.35 - (v - 2) / 28 * 0.25
    if u >= 24.5 or v >= 28.5:
        shade -= 0.35
    return (PAPER, shade)


def glyph_lines(u, v):
    if 9 <= u < 23 and any(r <= v < r + 1.2 for r in (11, 15, 19, 23)):
        return (INK, 0.6)
    return None


def glyph_bang(ramp):
    def f(u, v):
        if 14.5 <= u < 17.5 and (7 <= v < 19 or 22 <= v < 25):
            return (ramp, 0.9 - (u - 14.5) * 0.25)
        return None
    return f


def glyph_band(u, v):
    if 9 <= u < 12.5 and 2 <= v < 30:
        return (REDINK, 0.9 - (u - 9) * 0.2)
    return None


def glyph_chip(u, v):
    if 11 <= u < 21 and 12 <= v < 22:
        edge = u < 12 or u >= 20 or v < 13 or v >= 21
        return (REDINK, 0.4 if edge else 0.9 - (u - 11) * 0.05)
    if (9.5 <= u < 11 or 21 <= u < 22.5) and 13 <= v < 21 and int(v) % 3 == 1:
        return (INK, 0.5)
    return None


def glyph_lens(u, v):
    d = math.hypot(u - 14, v - 15)
    if 3.8 <= d < 6:
        return (INK, 0.7)
    if d < 3.8:
        return (SCREEN, 1.0 - d / 5)
    if 18 <= u < 23 and abs((v - 15) - (u - 14)) < 1.6 and v > 18:
        return (INK, 0.4)
    return None


def glyph_question(u, v):
    d = math.hypot(u - 16, v - 12)
    if 3.4 <= d < 6 and (v < 12 or u > 16):
        return (INK, 0.6)
    if 14.5 <= u < 17.5 and (14 <= v < 20 or 22 <= v < 25):
        return (INK, 0.6)
    return None


def on_page(glyph):
    def f(u, v):
        base = page_shape(u, v)
        if base is None:
            return None
        return glyph(u, v) or base
    return f


def computer_shape(u, v):
    if 4 <= u < 28 and 3 <= v < 20:
        if 7 <= u < 25 and 6 <= v < 17:
            return (SCREEN, 1.0 - (u - 7) / 18 * 0.5 - (v - 6) / 11 * 0.4)
        shade = 1.0 - (u - 4) / 24 * 0.4 - (v - 3) / 17 * 0.3
        if u >= 27 or v >= 19:
            shade -= 0.3
        return (BEIGE, shade)
    if 13 <= u < 19 and 20 <= v < 23:
        return (BEIGE, 0.35)
    if 23 <= v < 29 and 2 + (28 - v) * 0.3 <= u < 30 - (28 - v) * 0.3:
        if 25 <= v < 27 and int(u) % 3 != 0 and 6 <= u < 26:
            return (BEIGE, 0.3)
        return (BEIGE, 0.85 - (v - 23) * 0.12)
    return None


def world_shape(u, v):
    nx, ny = (u - 16) / 13, (v - 16) / 13
    d2 = nx * nx + ny * ny
    if d2 > 1.0:
        return None
    h = math.sqrt(1.0 - d2)
    lit = nx * LIGHT[0] + ny * LIGHT[1] + h * LIGHT[2]
    shade = 0.2 + 0.85 * max(0.0, lit)
    ring = math.sqrt(max(1e-6, 1 - ny * ny))
    grid = any(abs(ny - k) < 0.07 for k in (-0.5, 0.0, 0.5)) or any(
        abs(nx / ring - k) < 0.09 for k in (-0.6, 0.0, 0.6)
    )
    return (GREEN, shade - (0.45 if grid else 0.0))


SUBJECTS = {
    "computer": (computer_shape, "mosaic.computer"),
    "world": (world_shape, "mosaic.world"),
    "protected_file": (on_page(glyph_band), "mosaic.protected_file"),
    "update": (on_page(glyph_chip), "mosaic.update"),
    "notice": (on_page(glyph_bang(INK)), "mosaic.notice"),
    "advisory": (on_page(glyph_bang(REDINK)), "mosaic.advisory"),
    "document": (on_page(glyph_lines), "mosaic.document"),
    "index": (on_page(glyph_lens), "mosaic.index"),
    "unknown": (on_page(glyph_question), "mosaic.unknown"),
}


def subject(c, name, ox, oy, size):
    """Rasterise subject `name` into the `size`-cell square at (ox, oy)."""
    shape = SUBJECTS[name][0]
    s = size / 32
    for y in range(GRID):
        for x in range(GRID):
            got = shape((x + 0.5 - ox) / s, (y + 0.5 - oy) / s)
            if got:
                c.put(x, y, tone(*got))


def blend(name, sky):
    """Subject `name` under the weather of sky class `sky` (None: plain)."""

    def draw(frame):
        c = Canvas()
        if sky is None:
            subject(c, name, 4, 4, 40)
        elif sky == "fog":
            # Fog veils the subject; it never replaces it (the subject
            # stays legible between and through thin haze bands). The
            # muted subject and the bands keep unknown from reading as the
            # plain or calm art.
            subject(c, name, 6, 6, 36)
            for key, color in c.cells.items():
                c.cells[key] = tuple(round(v * 0.7 + m * 0.3) for v, m in zip(color, VEIL))
            haze_over(
                c,
                ((9, 2, 30, 2), (16, 14, 45, 2), (23, 3, 36, 2), (30, 12, 46, 2), (37, 1, 32, 2)),
                frame,
            )
        else:
            # The weather sits whole inside the cell with a clear top row:
            # the sun's rays and the clouds' top lobes reach no higher than
            # row 1 (a sun at row 9 with 6.5-cell rays ran 3.5 cells past
            # the top and aired cut off).
            subject(c, name, 10, 19, 28)
            if sky == "calm":
                sun(c, 24, 11, 5, frame, rays=10, reach=4.5)
            elif sky == "clearing":
                sun(c, 31, 10, 4, frame, rays=10, reach=4.5)
                cloud_at(c, WHITE_CLOUD, 20, 12, 0.62)
            elif sky == "disturbance":
                cloud_at(c, GREY_CLOUD, 24, 11, 0.62)
                bars(c, ((19, 2, 16, 2), (24, 34, 47, 2)), WIND, frame)
            elif sky == "showers":
                cloud_at(c, WHITE_CLOUD, 24, 11, 0.66)
                rain(c, (17, 26, 35), 17, 47, frame)
            elif sky == "watch":
                cloud_at(c, WHITE_CLOUD, 24, 11, 0.66, band=(-1, 2, AMBER))
                rain(c, (20, 32), 17, 47, frame)
            elif sky == "warning":
                cloud_at(c, GREY_CLOUD, 24, 11, 0.66, band=(-2, 2, RED))
                rain(c, (16, 25, 34), 17, 47, frame)
            elif sky == "storm":
                cloud_at(c, DARK_CLOUD, 24, 12, 0.7)
                rain(c, (14, 37), 17, 47, frame)
                bolt_at(c, 15, 31, 25)
        return c

    return draw


def calm(frame):
    c = Canvas()
    sun(c, 24, 24, 11, frame)
    return c


def clearing(frame):
    c = Canvas()
    sun(c, 30, 17, 9, frame, rays=10)
    cloud(c, WHITE_CLOUD, dx=-6, dy=8)
    return c


def disturbance(frame):
    c = Canvas()
    cloud(c, GREY_CLOUD, dy=-4)
    bars(c, ((32, 8, 30, 2), (37, 18, 42, 2), (42, 6, 26, 2)), WIND, frame)
    return c


def showers(frame):
    c = Canvas()
    cloud(c, WHITE_CLOUD, dy=-4)
    rain(c, (16, 25, 34), 29, 46, frame)
    return c


def watch(frame):
    c = Canvas()
    cloud(c, WHITE_CLOUD, dy=-3, band=(21, 25, AMBER))
    rain(c, (19, 31), 30, 46, frame)
    return c


def warning(frame):
    c = Canvas()
    cloud(c, GREY_CLOUD, dy=-3, band=(19, 25, RED))
    rain(c, (15, 24, 33), 30, 46, frame)
    return c


def storm(frame):
    c = Canvas()
    cloud(c, DARK_CLOUD, dy=-5)
    rain(c, (14, 36), 28, 46, frame)
    bolt = ((28, 25), (24, 33), (28, 33), (22, 44))
    # A still zigzag: two filled parallelograms.
    for (ax, ay), (bx, by) in ((bolt[0], bolt[1]), (bolt[2], bolt[3])):
        for y in range(ay, by + 1):
            t = (y - ay) / max(1, by - ay)
            x = round(ax + (bx - ax) * t)
            for w in range(4):
                c.put(x + w, y, BOLT[min(w, len(BOLT) - 1)])
    for x in range(24, 32):
        c.put(x, 33, BOLT[1])
    return c


def fog(frame):
    """Low visibility: staggered haze bars and no sun or cloud, so it never
    reads as the calm sky."""
    c = Canvas()
    bars(
        c,
        ((10, 10, 38, 3), (17, 4, 26, 3), (17, 29, 44, 3), (24, 8, 40, 3), (31, 3, 20, 3), (31, 23, 42, 3), (38, 10, 36, 3)),
        HAZE,
        frame,
    )
    return c


ICONS = {
    "calm": (calm, "Sun alone: no new reports or no widespread harm established."),
    "clearing": (clearing, "Sun breaking past a cloud: same-event evidence of recovery."),
    "disturbance": (disturbance, "Grey cloud with wind streaks: research or advisories on the horizon."),
    "showers": (showers, "Cloud with rain: observed, scoped incidents."),
    "watch": (watch, "Cloud with an amber band and light rain: a watch."),
    "warning": (warning, "Grey cloud with a red band and rain: a warning."),
    "storm": (storm, "Dark cloud with a lightning bolt: severe, where the severe gate is met."),
    "fog": (fog, "Staggered grey haze bars: visibility poor, not enough current evidence."),
}


def entry(ident, rel, data, size, meaning):
    return {
        "id": ident,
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


def write(rel, data):
    with open(os.path.join(ROOT, rel), "wb") as out:
        out.write(data)


# Blends the station draws: every subject a page can carry with weather
# under every sky (the computer on the Conditions page, its outlook row and
# the Extended Forecast; the product subjects in the heading field), and
# each subject plain for pages that carry no condition.
WEATHER_SUBJECTS = ("computer", "world", "protected_file", "update", "notice", "document", "advisory")
BLENDS = [(name, sky) for name in WEATHER_SUBJECTS for sky in ICONS] + [(name, None) for name in SUBJECTS]


def blend_entry(ident, rel, data, size, name, sky):
    weather = f"{sky} sky" if sky else "no weather"
    item = entry(ident, rel, data, size, f"{SUBJECTS[name][1]} subject, {weather}.")
    item["category"] = "blend"
    item["provenance"] = (
        f"station-original, derived from Mosaic {SUBJECTS[name][1]} (public domain) and station sky art"
    )
    return item


def main():
    for name in os.listdir(HERE):
        if name.startswith(("sky-", "blend-")) and name.endswith(".png"):
            os.remove(os.path.join(HERE, name))
    manifest = []
    for name, (draw, meaning) in ICONS.items():
        still = draw(0)
        rel = f"assets/sky/sky-{name}-48.png"
        data = still.png(48)
        write(rel, data)
        manifest.append(entry(f"sky.{name}.48", rel, data, 48, meaning))
        for frame in range(FRAMES):
            suffix = "" if frame == 0 else f"-f{frame}"
            rel = f"assets/sky/sky-{name}-96{suffix}.png"
            data = draw(frame).png(96)
            write(rel, data)
            ident = f"sky.{name}.96" + ("" if frame == 0 else f".f{frame}")
            manifest.append(entry(ident, rel, data, 96, meaning))
    for name, sky in BLENDS:
        draw = blend(name, sky)
        label = sky or "plain"
        stem = f"blend-{name.replace('_', '-')}-{label}"
        rel = f"assets/sky/{stem}-48.png"
        data = draw(0).png(48)
        write(rel, data)
        manifest.append(blend_entry(f"blend.{name}.{label}.48", rel, data, 48, name, sky))
        for frame in range(FRAMES if sky else 1):
            suffix = "" if frame == 0 else f"-f{frame}"
            rel = f"assets/sky/{stem}-96{suffix}.png"
            data = draw(frame).png(96)
            write(rel, data)
            ident = f"blend.{name}.{label}.96" + ("" if frame == 0 else f".f{frame}")
            manifest.append(blend_entry(ident, rel, data, 96, name, sky))
    with open(os.path.join(HERE, "manifest.json"), "w") as out:
        json.dump(manifest, out, indent=2)
        out.write("\n")


if __name__ == "__main__":
    main()
