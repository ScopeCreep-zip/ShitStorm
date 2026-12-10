import importlib.util, pathlib, tempfile, hashlib, subprocess, json
p=pathlib.Path(__file__).with_name('acquire-music.py');s=importlib.util.spec_from_file_location('music',p);m=importlib.util.module_from_spec(s);s.loader.exec_module(m)
with tempfile.TemporaryDirectory() as d:
 p=pathlib.Path(d)/'synthetic.mp3';q=p.with_suffix('.wav');subprocess.run(['ffmpeg','-v','error','-f','lavfi','-i','sine=frequency=440:duration=5','-y',str(p)],check=True);data=p.read_bytes();pin={'published_bytes':len(data),'published_sha1':hashlib.sha1(data).hexdigest()};assert m.verify_bytes(data,pin)==hashlib.sha256(data).hexdigest()
 try:m.verify_bytes(data+b'x',pin)
 except ValueError:pass
 else:raise AssertionError('tamper accepted')
 x=m.decode(p,q);assert 239000<=x['sample_count']<=241000;assert float(x['measured_lufs'])<0
 result={'test':'synthetic MP3 only, not a broadcast asset','digest_match':'pass','tampered_bytes':'rejected','decode':'pass',**x};print(json.dumps(result,indent=2))
