#!/usr/bin/env python3
"""Development-only acquisition; never grants runtime approval."""
import argparse, hashlib, json, pathlib, re, ssl, subprocess, tempfile, urllib.request, urllib.parse, wave
ROOT=pathlib.Path(__file__).resolve().parents[1]
class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self,*args,**kwargs): raise ValueError('redirect rejected')
def verify_bytes(data,pin):
    if len(data)!=pin['published_bytes'] or hashlib.sha1(data).hexdigest()!=pin['published_sha1']:
        raise ValueError('recording does not match archived identity')
    return hashlib.sha256(data).hexdigest()
def fetch(pin):
    u=urllib.parse.urlsplit(pin['url']); size=pin['published_bytes']
    if u.scheme!='https' or u.netloc!='upload.wikimedia.org' or not re.fullmatch(r'/wikipedia/commons/[a-f0-9]/[a-f0-9]{2}/[^/]+\.mp3',u.path) or u.query or u.fragment or not 0<size<=64*1024*1024: raise ValueError('invalid pinned destination or size')
    opener=urllib.request.build_opener(urllib.request.ProxyHandler({}),urllib.request.HTTPSHandler(context=ssl.create_default_context()),NoRedirect())
    with opener.open(urllib.request.Request(pin['url'],headers={'User-Agent':'PacketWeather-development/0.19 (asset verification)'}),timeout=5) as response:
        if response.status!=200: raise ValueError('non-200 response')
        data=response.read(size+1)
    verify_bytes(data,pin);return data
def decode(src,dst):
    probe=json.loads(subprocess.check_output(['ffprobe','-v','error','-protocol_whitelist','file','-show_streams','-show_format','-of','json',str(src)],timeout=15))
    streams=probe['streams']; duration=float(probe['format']['duration'])
    if len([s for s in streams if s['codec_type']=='audio'])!=1 or not 0<duration<=1200: raise ValueError('invalid audio stream or duration')
    subprocess.run(['ffmpeg','-nostdin','-v','error','-protocol_whitelist','file','-i',str(src),'-map','0:a:0','-vn','-sn','-dn','-t','1200','-ac','2','-ar','48000','-c:a','pcm_s16le','-y',str(dst)],check=True,timeout=90)
    with wave.open(str(dst),'rb') as w:
        assert (w.getframerate(),w.getnchannels(),w.getsampwidth())==(48000,2,2); frames=w.getnframes()
    result=subprocess.run(['ffmpeg','-nostdin','-hide_banner','-protocol_whitelist','file','-i',str(dst),'-af','loudnorm=I=-18:TP=-2:LRA=11:print_format=json','-f','null','-'],capture_output=True,text=True,timeout=90,check=True)
    measurements=json.loads(result.stderr[result.stderr.rfind('{'):result.stderr.rfind('}')+1]);return {'sample_count':frames,'measured_lufs':measurements['input_i'],'measured_dbtp':measurements['input_tp'],'pcm_sha256':hashlib.sha256(dst.read_bytes()).hexdigest()}
def main():
    ap=argparse.ArgumentParser();ap.add_argument('--output',type=pathlib.Path,required=True);ap.add_argument('--local',type=pathlib.Path);ap.add_argument('--track');a=ap.parse_args()
    if a.local and not a.track:ap.error('--local requires --track')
    tracks=json.loads((ROOT/'production/music/catalog.json').read_text())['tracks']; selected=[t for t in tracks if t.get('archive_recording') and (not a.track or a.track==t['id'])]; results=[]
    if not selected:ap.error('no matching archived recording')
    for t in selected:
        pin=t['archive_recording'];id=t['id'];r={'id':id,'approved':False}
        try:
            if a.local:
                with a.local.open('rb') as f:data=f.read(pin['published_bytes']+1)
            else:data=fetch(pin)
            digest=verify_bytes(data,pin)
            with tempfile.TemporaryDirectory() as tmp:
                src=pathlib.Path(tmp)/'original.mp3'; dst=pathlib.Path(tmp)/'pcm.wav';src.write_bytes(data);m=decode(src,dst)
                folder=a.output/id;folder.mkdir(parents=True,exist_ok=True);(folder/'original.mp3').write_bytes(data);(folder/'pcm.wav').write_bytes(dst.read_bytes());r.update(m,sha256=digest,license=pin['declared_license'],attribution=pin['attribution'],status='staged_not_approved');(folder/'manifest.json').write_text(json.dumps(r,indent=2)+'\n')
        except Exception as e:r.update(status='failed',error=str(e))
        results.append(r)
    print(json.dumps(results,indent=2));return 0 if all(r['status']=='staged_not_approved' for r in results) else 1
if __name__=='__main__':raise SystemExit(main())
