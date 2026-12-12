#!/usr/bin/env python3
"""Download the music library listed in production/music/catalog.json.

Each track goes to production/music/tracks/<id>.<ext> unchanged, and the
catalog records its local path, SHA-256 and status "acquired". Run from the
repository root:  python3 -I tools/fetch-music.py
"""
import hashlib
import json
import pathlib
import sys
import urllib.parse
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
CATALOG = ROOT / "production/music/catalog.json"
TRACKS = ROOT / "production/music/tracks"
MAX_BYTES = 64 * 1024 * 1024

INCOMPETECH = "https://incompetech.com/music/royalty-free/mp3-royaltyfree/"
AUDIONAUTIX = "https://audionautix.com/Music/"
OPENGAMEART = "https://opengameart.org/sites/default/files/"


def download_url(track):
    source = track["source_url"]
    if "incompetech.com" in source:
        return INCOMPETECH + urllib.parse.quote(track["title"] + ".mp3")
    name = track.get("source_file")
    if not name:
        raise ValueError(f"{track['id']}: no source_file")
    if "audionautix.com" in source:
        return AUDIONAUTIX + urllib.parse.quote(name)
    if "opengameart.org" in source:
        return OPENGAMEART + urllib.parse.quote(name)
    raise ValueError(f"{track['id']}: unknown host in {source}")


def fetch(url):
    request = urllib.request.Request(url, headers={"User-Agent": "station-music-fetch/0.1"})
    with urllib.request.urlopen(request, timeout=60) as response:
        data = response.read(MAX_BYTES + 1)
    if len(data) > MAX_BYTES:
        raise ValueError("file too large")
    return data


def main():
    catalog = json.loads(CATALOG.read_text())
    TRACKS.mkdir(parents=True, exist_ok=True)
    failures = 0
    catalog_changed = False
    for track in catalog["tracks"]:
        try:
            url = download_url(track)
            ext = pathlib.PurePosixPath(urllib.parse.urlparse(url).path).suffix.lower()
            path = TRACKS / f"{track['id']}{ext}"
            expected = track.get("sha256")
            if expected is not None:
                expected = expected.lower()
            if expected and path.exists() and expected == hashlib.sha256(path.read_bytes()).hexdigest():
                print(f"ok      {track['id']} (already present)")
                continue
            data = fetch(url)
            digest = hashlib.sha256(data).hexdigest()
            if expected is not None and digest != expected:
                raise ValueError(f"SHA-256 mismatch: expected {expected}, got {digest}")
            path.write_bytes(data)
            track["local_path"] = f"tracks/{path.name}"
            if expected is None:
                track["sha256"] = digest
            track["download_url"] = url
            track["status"] = "acquired"
            catalog_changed = True
            print(f"fetched {track['id']} {len(data) // 1024} KiB")
        except Exception as err:  # keep going; report at the end
            failures += 1
            print(f"FAILED  {track['id']}: {err}", file=sys.stderr)
    if catalog_changed:
        CATALOG.write_text(json.dumps(catalog, indent=2, ensure_ascii=False) + "\n")
    print(f"{len(catalog['tracks']) - failures} of {len(catalog['tracks'])} tracks present")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
