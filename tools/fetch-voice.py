#!/usr/bin/env python3
"""Download the station's Piper voice and record it in tts-engine.json.

The model and its config go to production/narration/voices/. Run from the
repository root:  python3 -I tools/fetch-voice.py [voice-id]
"""
import hashlib
import json
import pathlib
import sys
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
ENGINE = ROOT / "production/narration/tts-engine.json"
VOICES = ROOT / "production/narration/voices"
BASE = "https://huggingface.co/rhasspy/piper-voices/resolve/main/"
DEFAULT_VOICE = "en_US-norman-medium"
VOICE_HASHES = {
    DEFAULT_VOICE: (
        "b9739443232a80a59c7d18810dd856899bf16a7964725f5ab81ea49b1351cb71",
        "6c2db7f558a4a8deb9fe822583c1c5105f6c4e834dd0f9de8ad17a888ee9fe1d",
    ),
}
MAX_BYTES = 512 * 1024 * 1024


def fetch(url, expected_hash):
    request = urllib.request.Request(url, headers={"User-Agent": "station-voice-fetch/0.1"})
    with urllib.request.urlopen(request, timeout=120) as response:
        data = response.read(MAX_BYTES + 1)
    if len(data) > MAX_BYTES:
        raise ValueError(f"{url}: file too large")
    digest = hashlib.sha256(data).hexdigest()
    if digest != expected_hash:
        raise ValueError(f"{url}: SHA-256 mismatch: expected {expected_hash}, got {digest}")
    return data


def main():
    voice = sys.argv[1] if len(sys.argv) > 1 else DEFAULT_VOICE
    if voice not in VOICE_HASHES:
        raise ValueError(f"{voice}: no pinned model and config SHA-256 values")
    model_hash, config_hash = VOICE_HASHES[voice]
    lang_region, name, quality = voice.split("-")
    lang = lang_region.split("_")[0]
    folder = f"{BASE}{lang}/{lang_region}/{name}/{quality}/"
    engine = json.loads(ENGINE.read_text())
    data = fetch(folder + f"{voice}.onnx", model_hash)
    config = fetch(folder + f"{voice}.onnx.json", config_hash)
    VOICES.mkdir(parents=True, exist_ok=True)
    (VOICES / f"{voice}.onnx").write_bytes(data)
    (VOICES / f"{voice}.onnx.json").write_bytes(config)
    engine["voice"] = voice
    engine["model_path"] = f"production/narration/voices/{voice}.onnx"
    engine["model_sha256"] = model_hash
    engine["note"] = (
        "Speech engine for station-tts. Piper runs as a separate process; text goes on "
        "standard input; {model} and {output} are filled in by the worker. Set `program` "
        "to the piper-tts executable on the host (tools/fetch-voice.py downloads the voice)."
    )
    ENGINE.write_text(json.dumps(engine, indent=2) + "\n")
    print(f"voice {voice}: {len(data) // (1024 * 1024)} MiB, sha256 {engine['model_sha256']}")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError) as err:
        sys.exit(str(err))
