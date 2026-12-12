#!/usr/bin/env python3
"""Build the station's condensed character-generator strike.

The WeatherSTAR 4000's lettering is narrow letters on a wide pitch: R08
sets about 28 characters across its text box, roughly 45 px apart and 49 px
tall at 1080 lines, with clear space between letters. Spleen's 16x32 strike
fills its cell, so beside the off-air captures it reads as a wide terminal
face. This script derives a 15x26 strike from Spleen 16x32 (BSD-2-Clause):

- Columns: each glyph loses two interior columns, one either side of the
  centre (cells 4-7 and 8-11), each merged into its neighbour with OR, so a
  stroke is never lost and symmetric letters stay symmetric. The 12-column
  letter body becomes 10, and one blank column is added on the right: the
  pitch stays wide (15) while the letters narrow.
- Rows: the six rows above the capitals (accents) become two (rows 0-2 and
  3-5 each merged with OR); one row of the capital zone above the x-height
  (rows 6-11) and one of the x-height zone (rows 12-25) are merged into a
  neighbour, choosing the row that differs least from it. Every glyph loses
  the same zone rows, so cap line, x-height and baseline stay aligned.
  Descenders (rows 26-31) are unchanged.

At three times the cell is 45x78 px with 54 px capitals; at two times
30x52 px with 36 px capitals.

Offline and stdlib only; the output is byte-for-byte reproducible, and the
fonts manifest entry is rewritten with the new SHA-256:

    python3 assets/fonts/build-condensed.py
"""

import hashlib
import json
import os
import re

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
SOURCE = "assets/fonts/spleen/spleen-16x32.bdf"
TARGET = "assets/fonts/condensed/packetweather-condensed-15x26.bdf"
FONT_ID = "font.station.condensed.15x26"
MANIFEST = os.path.join(HERE, "manifest.json")

SRC_W, SRC_H = 16, 32
OUT_W, OUT_H = 15, 26
DESCENT = 6
ACCENT_GROUPS = ((0, 1, 2), (3, 4, 5))
CAP_ZONE = range(6, 12)
X_ZONE = range(12, 26)
LEFT_COLUMNS = range(4, 8)
RIGHT_COLUMNS = range(8, 12)


def parse(text):
    """Encoded glyphs of a fixed-cell 16x32 BDF as rows of 16-bit ints."""
    glyphs = []
    pattern = re.compile(
        r"STARTCHAR (.*?)\nENCODING (-?\d+)\n.*?BBX (\d+) (\d+) (-?\d+) (-?\d+)\nBITMAP\n(.*?)ENDCHAR",
        re.S,
    )
    for match in pattern.finditer(text):
        name, code = match.group(1), int(match.group(2))
        box = tuple(int(v) for v in match.group(3, 4, 5, 6))
        if code < 0:
            continue
        if box != (SRC_W, SRC_H, 0, -DESCENT):
            raise SystemExit(f"{name}: unexpected glyph box {box}")
        rows = [int(row, 16) for row in match.group(7).split()]
        if len(rows) != SRC_H:
            raise SystemExit(f"{name}: {len(rows)} rows")
        glyphs.append((name, code, rows))
    return glyphs


def bits(row, width):
    return [(row >> (width - 1 - x)) & 1 for x in range(width)]


def difference(a, b):
    return sum(x != y for x, y in zip(a, b))


def merge_rows(rows, zone):
    """Merge the zone row that differs least from its lower neighbour into
    it (the middle of the zone on a tie)."""
    middle = (zone.start + zone.stop - 1) / 2
    candidates = [r for r in zone if r + 1 < zone.stop]
    pick = min(candidates, key=lambda r: (difference(rows[r], rows[r + 1]), abs(r - middle), r))
    merged = [a | b for a, b in zip(rows[pick], rows[pick + 1])]
    return rows[:pick] + [merged] + rows[pick + 2 :]


def merge_column(columns, span, toward):
    """Merge the column of `span` that differs least from its neighbour on
    the `toward` side (+1 right, -1 left) into it."""
    middle = (span.start + span.stop - 1) / 2
    pick = min(
        span,
        key=lambda c: (difference(columns[c], columns[c + toward]), abs(c - middle), c),
    )
    other = pick + toward
    columns[other] = [a | b for a, b in zip(columns[pick], columns[other])]
    del columns[pick]


def condense(rows):
    grid = [bits(row, SRC_W) for row in rows]
    # Columns first, on the full-height glyph.
    columns = [[grid[y][x] for y in range(SRC_H)] for x in range(SRC_W)]
    # The right merge first, so the left span's indices are unchanged.
    merge_column(columns, RIGHT_COLUMNS, -1)
    merge_column(columns, LEFT_COLUMNS, +1)
    columns.append([0] * SRC_H)
    grid = [[columns[x][y] for x in range(OUT_W)] for y in range(SRC_H)]
    # Rows: accent groups, then one row of each zone, lower zone first.
    accents = [[max(grid[r][x] for r in group) for x in range(OUT_W)] for group in ACCENT_GROUPS]
    body = merge_rows(grid, X_ZONE)
    body = merge_rows(body, CAP_ZONE)
    out = accents + body[6:]
    if len(out) != OUT_H:
        raise SystemExit(f"condensed to {len(out)} rows")
    return out


def hex_row(cells):
    value = 0
    for cell in cells:
        value = (value << 1) | cell
    # BDF rows are padded on the right to whole bytes.
    return f"{value << (16 - OUT_W):04X}"


def header(count, source_sha):
    return "\n".join(
        [
            "STARTFONT 2.1",
            "COMMENT PacketWeather Condensed 15x26, built by assets/fonts/build-condensed.py",
            f"COMMENT from Spleen 16x32 2.3.0 ({SOURCE}, SHA-256 {source_sha}).",
            "COMMENT Spleen: Copyright (c) 2018-2026, Frederic Cambus, https://www.cambus.net/",
            "COMMENT Released under the BSD 2-Clause license; see assets/fonts/spleen/LICENSE.",
            "COMMENT SPDX-License-Identifier: BSD-2-Clause",
            "FONT -packetweather-condensed-medium-r-normal--26-260-72-72-C-150-ISO10646-1",
            "SIZE 26 72 72",
            f"FONTBOUNDINGBOX {OUT_W} {OUT_H} 0 -{DESCENT}",
            "STARTPROPERTIES 4",
            'FAMILY_NAME "PacketWeather Condensed"',
            'COPYRIGHT "Spleen: Copyright (c) 2018-2026, Frederic Cambus"',
            f"FONT_ASCENT {OUT_H - DESCENT}",
            f"FONT_DESCENT {DESCENT}",
            "ENDPROPERTIES",
            f"CHARS {count}",
        ]
    )


def main():
    with open(os.path.join(ROOT, SOURCE), "rb") as src:
        source_bytes = src.read()
    source_sha = hashlib.sha256(source_bytes).hexdigest()
    glyphs = parse(source_bytes.decode("utf-8"))
    lines = [header(len(glyphs), source_sha)]
    for name, code, rows in glyphs:
        lines.append(f"STARTCHAR {name}")
        lines.append(f"ENCODING {code}")
        lines.append(f"SWIDTH {OUT_W * 1000 // OUT_H} 0")
        lines.append(f"DWIDTH {OUT_W} 0")
        lines.append(f"BBX {OUT_W} {OUT_H} 0 -{DESCENT}")
        lines.append("BITMAP")
        lines.extend(hex_row(row) for row in condense(rows))
        lines.append("ENDCHAR")
    lines.append("ENDFONT")
    data = ("\n".join(lines) + "\n").encode("utf-8")
    path = os.path.join(ROOT, TARGET)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as out:
        out.write(data)

    with open(MANIFEST) as manifest_file:
        manifest = json.load(manifest_file)
    entry = {
        "id": FONT_ID,
        "category": "font",
        "family": "PacketWeather Condensed",
        "style": "15x26 (BDF), derived from Spleen 16x32",
        "path": TARGET,
        "sha256": hashlib.sha256(data).hexdigest(),
        "license": "BSD-2-Clause",
        "license_path": "assets/fonts/spleen/LICENSE",
        "author": "Frederic Cambus (Spleen); condensed by PacketWeather",
        "source": "https://github.com/fcambus/spleen/releases/download/2.3.0/spleen-2.3.0.tar.gz",
        "provenance": f"Built offline by assets/fonts/build-condensed.py from {SOURCE} (SHA-256 {source_sha})",
        "status": "selected; text pages at 3x (78 px), titles, clock and the lower display line at 2x (52 px)",
    }
    manifest = [e for e in manifest if e["id"] != FONT_ID]
    licence = next(i for i, e in enumerate(manifest) if e["category"] == "license")
    manifest.insert(licence, entry)
    with open(MANIFEST, "w") as manifest_file:
        json.dump(manifest, manifest_file, indent=2, ensure_ascii=False)
        manifest_file.write("\n")


if __name__ == "__main__":
    main()
