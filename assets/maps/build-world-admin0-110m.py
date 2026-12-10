#!/usr/bin/env python3
"""Build assets/maps/world-admin0-110m.json from Natural Earth.

Offline build step, not loaded by the station. Input is the unmodified
Natural Earth 1:110m Admin 0 - Countries GeoJSON (public domain):

  https://raw.githubusercontent.com/nvkelso/natural-earth-vector/9380cca83db5f9aef52d5e762765100745f84b27/geojson/ne_110m_admin_0_countries.geojson
  sha256 6866c877d39cba9c357620878839b336d569f8c662d3cfab4cb1dbe2d39c977f

Output: equirectangular (plate carree) coordinates quantised to tenths of a
degree, x = (lon + 180) * 10, y = (85 - lat) * 10, so the frame is 3600 x
1420 units covering 180W-180E, 57S-85N. Antarctica is left out (no
connectivity measurements are mapped there and it would take a third of the
height). Rings are simplified with Douglas-Peucker at 0.1 degree, which is
below the 1:110m source accuracy. Each country keeps its ISO 3166-1 alpha-2
code (ISO_A2_EH, which fills France and Norway; "-99" becomes ""), its
English short name and the Natural Earth label point.

Usage: python3 -I build-world-admin0-110m.py <input.geojson> <output.json>
"""

import hashlib
import json
import sys

SOURCE_URL = (
    "https://raw.githubusercontent.com/nvkelso/natural-earth-vector/"
    "9380cca83db5f9aef52d5e762765100745f84b27/geojson/ne_110m_admin_0_countries.geojson"
)
SOURCE_SHA256 = "6866c877d39cba9c357620878839b336d569f8c662d3cfab4cb1dbe2d39c977f"
LON_MIN, LON_MAX, LAT_MIN, LAT_MAX = -180, 180, -57, 85
UNITS = 10
TOLERANCE = 1.0  # in output units (0.1 degree)


def project(lon, lat):
    x = round((lon - LON_MIN) * UNITS)
    y = round((LAT_MAX - lat) * UNITS)
    if not (0 <= x <= (LON_MAX - LON_MIN) * UNITS and 0 <= y <= (LAT_MAX - LAT_MIN) * UNITS):
        raise SystemExit(f"point {lon},{lat} outside the map frame")
    return x, y


def perpendicular(p, a, b):
    (px, py), (ax, ay), (bx, by) = p, a, b
    dx, dy = bx - ax, by - ay
    if dx == 0 and dy == 0:
        return ((px - ax) ** 2 + (py - ay) ** 2) ** 0.5
    return abs(dy * px - dx * py + bx * ay - by * ax) / (dx * dx + dy * dy) ** 0.5


def simplify(points):
    if len(points) < 3:
        return points
    keep = [False] * len(points)
    keep[0] = keep[-1] = True
    stack = [(0, len(points) - 1)]
    while stack:
        first, last = stack.pop()
        best, index = 0.0, None
        for i in range(first + 1, last):
            d = perpendicular(points[i], points[first], points[last])
            if d > best:
                best, index = d, i
        if index is not None and best > TOLERANCE:
            keep[index] = True
            stack.append((first, index))
            stack.append((index, last))
    return [p for p, k in zip(points, keep) if k]


def ring(coordinates):
    points = []
    for lon, lat in coordinates:
        p = project(lon, lat)
        if not points or points[-1] != p:
            points.append(p)
    if len(points) > 1 and points[0] == points[-1]:
        points.pop()
    points = simplify(points + [points[0]])[:-1] if len(points) > 3 else points
    return points


def main():
    source, target = sys.argv[1], sys.argv[2]
    raw = open(source, "rb").read()
    digest = hashlib.sha256(raw).hexdigest()
    if digest != SOURCE_SHA256:
        raise SystemExit(f"input sha256 {digest} is not the pinned source")
    data = json.loads(raw)
    countries = []
    for feature in data["features"]:
        props = feature["properties"]
        if props["ISO_A3"] == "ATA" or props["NAME"] == "Antarctica":
            continue
        code = props.get("ISO_A2_EH") or props["ISO_A2"]
        if code == "-99":
            code = ""
        geometry = feature["geometry"]
        polygons = geometry["coordinates"]
        if geometry["type"] == "Polygon":
            polygons = [polygons]
        rings = []
        for polygon in polygons:
            for coordinates in polygon:
                points = ring(coordinates)
                if len(points) >= 3:
                    rings.append([v for p in points for v in p])
        label = project(props["LABEL_X"], props["LABEL_Y"])
        countries.append(
            {"iso_a2": code, "name": props["NAME"], "label": list(label), "rings": rings}
        )
    countries.sort(key=lambda c: (c["iso_a2"] or "~", c["name"]))
    out = {
        "format": "packetweather-map-1",
        "source": SOURCE_URL,
        "source_sha256": SOURCE_SHA256,
        "projection": "equirectangular",
        "lon_min": LON_MIN,
        "lon_max": LON_MAX,
        "lat_min": LAT_MIN,
        "lat_max": LAT_MAX,
        "units_per_degree": UNITS,
        "width": (LON_MAX - LON_MIN) * UNITS,
        "height": (LAT_MAX - LAT_MIN) * UNITS,
        "countries": countries,
    }
    with open(target, "w", encoding="utf-8") as f:
        json.dump(out, f, separators=(",", ":"), ensure_ascii=False)
        f.write("\n")
    points = sum(len(r) // 2 for c in countries for r in c["rings"])
    print(f"{len(countries)} countries, {points} points")


if __name__ == "__main__":
    main()
