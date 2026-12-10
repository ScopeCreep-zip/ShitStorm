"""Local QA renderer for compiled test plans; no live capture, no network, no release authorization.
The original assets are from the existing Mosaic manifest. The installed development font is NOT shipped.
"""
from pathlib import Path
from datetime import timedelta
import argparse,hashlib,json,math,os,subprocess,wave,tempfile
import numpy as np
from PIL import Image,ImageDraw,ImageFont,ImageColor
from reference import ROOT,load,timestamp
L=load('production/layouts.json');P=L['palette'];S=L['type_sizes'];A={a['id']:a for a in load('assets/manifest.json')};FPS=30;RATE=48000
FONT=Path(os.environ.get('PW_QA_FONT','/usr/share/fonts/truetype/dejavu/DejaVuSansCondensed-Bold.ttf'))
FONTS={};IMAGES={};W,H=L['canvas'];OUT=ROOT/'qa';OUT.mkdir(exist_ok=True)
def font(role):
    if role not in FONTS:FONTS[role]=ImageFont.truetype(str(FONT),S[role])
    return FONTS[role]
def rgb(x):return ImageColor.getrgb(P[x])
def rect(draw,x,y,w,h,fill):
    if w and h:draw.rectangle((x,y,x+w-1,y+h-1),fill=fill)
def wrap(text,f,w):
    words=text.split();lines=[];cur=''
    for word in words:
        test=(cur+' '+word).strip()
        if f.getlength(test)<=w:cur=test
        else:
            if cur:lines.append(cur)
            if f.getlength(word)>w:raise ValueError('word overflow: '+word)
            cur=word
    if cur:lines.append(cur)
    return lines

def texttile(text,role,w,h,palette='text',align='left'):
    f=font(role);lines=wrap(text,f,w-6);step=math.ceil(S[role]*L['rules']['line_height_multiplier']);
    actual=max((i*step+f.getbbox(line,anchor='lt')[3]+3 for i,line in enumerate(lines)),default=0)
    if actual>h:raise ValueError(f'text overflow role={role} {w}x{h}: {text}')
    tile=Image.new('RGBA',(w,h));d=ImageDraw.Draw(tile);y=0
    for s in lines:
        x=3 if align=='left' else (w-f.getlength(s))/2 if align=='center' else w-3-f.getlength(s)
        d.text((x+3,y+3),s,font=f,fill=rgb('shadow'),anchor='lt');d.text((x,y),s,font=f,fill=rgb(palette),anchor='lt');y+=step
    return tile

def paint(im,n,frame,block_start,caption=None):
    x,y,w,h=n['rect'];op=n['op'];d=ImageDraw.Draw(im)
    if op=='banded_gradient':
        a=np.array(rgb(n['palette_from']));b=np.array(rgb(n['palette_to']));bands=n['bands']
        for k in range(bands):
            v=tuple(map(int,a+(b-a)*k/(bands-1)));start=k*h//bands;end=(k+1)*h//bands;rect(d,x,y+start,w,end-start,v)
    elif op in ('rect','bevel'):
        rect(d,x,y,w,h,rgb(n['palette']))
        if op=='bevel':
            d.line([(x,y+h-1),(x,y),(x+w-1,y)],fill=rgb('border_light'),width=3);d.line([(x+w-1,y),(x+w-1,y+h-1),(x,y+h-1)],fill=rgb('border_dark'),width=3)
    elif op=='text':
        t=texttile(n['text'],n['role'],w,h,n.get('palette','text'),n.get('align','left'));im.paste(t,(x,y),t)
    elif op=='sprite':
        a=A[n['asset_id']];p=ROOT/a['path'];key=(a['id'],w,h)
        if key not in IMAGES:
            if hashlib.sha256(p.read_bytes()).hexdigest()!=n['asset_sha256']:raise ValueError('asset digest mismatch')
            IMAGES[key]=Image.open(p).convert('RGBA').resize((w,h),Image.Resampling.NEAREST)
        t=IMAGES[key];im.paste(t,(x,y),t)
    elif op=='map_scope':
        from geography_reference import render_map
        q=n['map_data'];im.paste(render_map(q['region_id'],w,h,q['geometry_sha256']),(x,y))
    elif op=='chart':
        ch=n['chart'];tile=Image.new('RGBA',(w,h));cd=ImageDraw.Draw(tile);lo,hi=ch['y_min'],ch['y_max'];times=[timestamp(p['at']).timestamp() for p in ch['points']];start,end=times[0],times[-1];pad=80;ph=h-70;pw=w-pad-20
        for i in range(5):
            val=lo+(hi-lo)*i/4;yy=ph-round(i*ph/4);cd.line((pad,yy,w-20,yy),fill=rgb('border_light'),width=1);cd.text((3,yy),f'{val:.1f}',font=font('metadata'),fill=rgb('text'),anchor='lm')
        prev=None
        for pt,t in zip(ch['points'],times):
            if pt['value'] is None:prev=None;continue
            px=pad+round((t-start)/max(1,end-start)*pw);py=ph-round((pt['value']-lo)/(hi-lo)*ph);cd.rectangle((px-6,py-6,px+6,py+6),fill=rgb('accent'))
            if prev is not None:cd.line((*prev,px,py),fill=rgb('accent'),width=4)
            prev=(px,py)
        cd.text((pad,ph+20),ch['start'][11:16]+' UTC',font=font('metadata'),fill=rgb('text'));cd.text((w-20,ph+20),ch['end'][11:16]+' UTC',font=font('metadata'),fill=rgb('text'),anchor='rt');im.paste(tile,(x,y),tile)
    elif op=='clock':
        clock=(timestamp(block_start)+timedelta(seconds=frame/FPS)).strftime('%H:%M UTC');t=texttile(clock,n['role'],w,h,'text','right');im.paste(t,(x,y),t)
    elif op=='crawl':
        tile=Image.new('RGBA',(w,h));cd=ImageDraw.Draw(tile);f=font(n['role']);span=math.ceil(f.getlength(n['text']))+n['gap_px'];offset=(frame*n['pixels_per_second']//FPS)%span
        for xx in range(-offset,w,span):cd.text((xx,2),n['text'],font=f,fill=rgb('accent'),anchor='lt')
        im.paste(tile,(x,y),tile)
    elif op=='reserved':
        if caption:
            t=texttile(caption,'metadata',w-24,h-12,'text','center');im.paste(t,(x+12,y+6),t)
    else:raise ValueError('unimplemented draw op '+op)

def render(p,frame,start,caption=None,static_only=False):
    im=Image.new('RGB',(W,H),rgb('field_bottom'))
    for n in p['nodes']:
        if static_only and n['op'] in ('clock','crawl','reserved'):continue
        paint(im,n,frame,start,caption)
    return im

def frame_gallery():
    failures=[];passes=[];plans=load('fixtures/expected/full-production-plans.json')
    for product,plan in plans.items():
        for i,p in enumerate(plan['pages']):
            try:
                im=render(p,p['start_frame']+30,'2026-12-09T03:00:00Z');dest=OUT/'frames'/f'{product}-{i:02}.png';dest.parent.mkdir(exist_ok=True);im.save(dest);passes.append(str(dest.relative_to(ROOT)))
            except ValueError as ex:failures.append({'product':product,'page':i,'reason':str(ex)})
    return {'rendered':passes,'failures':failures,'font':str(FONT),'font_sha256':hashlib.sha256(FONT.read_bytes()).hexdigest(),'status':'QA only; font not distributed; artwork not approved'}

def pcm(text,tmp):
    # Fixed local eSpeak for timing QA only; not an approved announcer, never live.
    raw=Path(tmp)/'speech.wav';subprocess.run(['espeak','-v','en-us','-s','150','-w',str(raw),'--stdin'],input=text.encode(),check=True,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    p=subprocess.run(['ffmpeg','-v','error','-i',str(raw),'-ar','48000','-ac','2','-f','f32le','-'],capture_output=True,check=True);return np.frombuffer(p.stdout,dtype='<f4').copy().reshape(-1,2)

def make_video():
    case=load('fixtures/expected/historical-source-plan.json');p=case['plan']['pages'][0];start=case['source']['known_at'];nframes=p['end_frame']-p['start_frame'];assert nframes<=900
    # This first historic page is one complete claim. Use short source prefix, not cut words; exact original approved claim retained.
    parts=[s for s in p['narration']['speech_parts'] if s['claim_ids']];assert len(parts)==1
    from presentation_reference import normalize_speech
    c=next(c for c in case['publication']['claims'] if c['claim_id']==parts[0]['claim_ids'][0]);text='Source: Microsoft, July 20, 2024. '+c['text'];spoken=normalize_speech(text)
    pcmall=np.zeros((nframes*1600,2),np.float32)
    with tempfile.TemporaryDirectory() as tmp:
        # Synthesize sentences separately to establish exact caption intervals. No auto time stretch or clipping.
        first='Source: Microsoft, July 20, 2024.';second=c['text'];cursor=p['narration']['allowed_start_sample']-p['start_sample'];cues=[]
        for sentence in (first,second):
            samples=pcm(normalize_speech(sentence),tmp);end=cursor+len(samples)
            if end>p['narration']['allowed_end_sample']-p['start_sample']:raise ValueError('measured speech does not fit')
            pcmall[cursor:end]=samples;cues.append({'start_sample':cursor,'end_sample':end,'caption_text':sentence,'claim_ids':c['claim_id']});cursor=end+int(.45*RATE)
        # Offline normalization of known speech test signal. Measure with decoded loudnorm, not peak-only.
        wav=Path(tmp)/'audio.wav'
        with wave.open(str(wav),'wb') as f:f.setnchannels(2);f.setsampwidth(2);f.setframerate(RATE);f.writeframes(np.clip(pcmall*32767,-32768,32767).astype('<i2').tobytes())
        probe=subprocess.run(['ffmpeg','-hide_banner','-i',str(wav),'-af','loudnorm=I=-18:TP=-2.5:LRA=7:print_format=json','-f','null','-'],capture_output=True,text=True,check=True).stderr
        measure=json.loads(probe[probe.rfind('{'):probe.rfind('}')+1]);gain=min(-18-float(measure['input_i']),-2.5-float(measure['input_tp']));pcmall*=10**(gain/20)
        with wave.open(str(wav),'wb') as f:f.setnchannels(2);f.setsampwidth(2);f.setframerate(RATE);f.writeframes(np.clip(pcmall*32767,-32768,32767).astype('<i2').tobytes())
        video=OUT/'historical-report-QA.mp4';base=render(p,0,start,static_only=True)
        cmd=['ffmpeg','-y','-loglevel','error','-f','rawvideo','-pix_fmt','rgb24','-s','1920x1080','-r','30','-i','pipe:0','-i',str(wav),'-vf','scale=out_color_matrix=bt709:out_range=tv,format=yuv420p','-c:v','libx264','-preset','ultrafast','-profile:v','high','-b:v','4500k','-minrate','4500k','-maxrate','4500k','-bufsize','9000k','-x264-params','nal-hrd=cbr:force-cfr=1','-g','60','-keyint_min','60','-sc_threshold','0','-bf','0','-color_primaries','bt709','-color_trc','bt709','-colorspace','bt709','-color_range','tv','-c:a','aac','-b:a','160k','-ar','48000','-ac','2','-movflags','+faststart',str(video)]
        proc=subprocess.Popen(cmd,stdin=subprocess.PIPE)
        try:
            for i in range(nframes):
                im=base.copy();cap=next((x['caption_text'] for x in cues if x['start_sample']<=i*1600<x['end_sample']),None)
                for n in p['nodes']:
                    if n['op'] in ('clock','crawl','reserved'):paint(im,n,i,start,cap)
                if i==90:im.save(OUT/'historical-report-QA.png')
                proc.stdin.write(im.tobytes())
            proc.stdin.close();assert proc.wait()==0
        finally:
            if proc.poll() is None:proc.kill()
        ff=json.loads(subprocess.check_output(['ffprobe','-v','error','-show_streams','-show_format','-of','json',str(video)]));v,a=ff['streams'];assert v['width']==1920 and v['height']==1080 and v['avg_frame_rate']=='30/1' and int(v['nb_frames'])==nframes and v['color_space']=='bt709' and a['sample_rate']=='48000'
        qc=subprocess.run(['ffmpeg','-hide_banner','-i',str(video),'-af','loudnorm=I=-18:TP=-2:LRA=7:print_format=json','-vn','-f','null','-'],capture_output=True,text=True,check=True).stderr;loudness=json.loads(qc[qc.rfind('{'):qc.rfind('}')+1]);
        result={'status':'Actual offline software encoded signal; not Twitch, VAAPI, final art or voice conformance','historical_source':case['source'],'frames':nframes,'audio_samples_per_channel_input':len(pcmall),'voice':'eSpeak 1.48.15 timing test ONLY, not a candidate or approved announcer','narration':cues,'gain_db':gain,'ffprobe':ff,'decoded_loudness':loudness,'sha256':hashlib.sha256(video.read_bytes()).hexdigest()}
        (OUT/'results'/'media-qc.json').write_text(json.dumps(result,indent=2)+'\n');print('Encoded',nframes,'frames; decoded LUFS',loudness['input_i'],'true peak',loudness['input_tp'])
if __name__=='__main__':
    parser=argparse.ArgumentParser();parser.add_argument('--video',action='store_true');args=parser.parse_args();res=frame_gallery();(OUT/'results'/'layout-qc.json').write_text(json.dumps(res,indent=2)+'\n');print(len(res['rendered']),'rendered pages,',len(res['failures']),'overflow failures');print(json.dumps(res['failures'],indent=2));
    if args.video:make_video()
