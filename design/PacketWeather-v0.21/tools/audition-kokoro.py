"""Run on a network-isolated host with Kokoro and model/voices pre-provisioned in HF cache. Not executed here."""
import os
os.environ["HF_HUB_OFFLINE"]="1"
os.environ["TRANSFORMERS_OFFLINE"]="1"
import json, pathlib, sys
import numpy as np
import soundfile as sf
from kokoro import KPipeline
root=pathlib.Path(__file__).resolve().parent.parent / "production/narration"
out=pathlib.Path(sys.argv[1]); out.mkdir(parents=True,exist_ok=True)
pipeline=KPipeline(lang_code="a", repo_id="hexgrad/Kokoro-82M")
for voice in ["am_michael","am_puck","am_fenrir","af_heart","af_bella","af_nicole","af_sarah"]:
 for speed in [0.85, 0.95, 1.0]:
  for item in json.loads((root/"audition.json").read_text()):
   parts=[audio for _,_,audio in pipeline(item["text"],voice=voice,speed=speed) if audio is not None]
   if not parts: raise RuntimeError("empty audio")
   sf.write(out/f"{voice}-{speed}-{item['id']}.wav",np.concatenate(parts),24000,subtype="PCM_16")
