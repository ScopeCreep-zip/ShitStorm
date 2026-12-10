"""Offline reference: verifies existing assets and compiles one synthetic 600s rundown. Not a renderer or transmitter."""
import json, hashlib, importlib.util
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
def load(path): return json.loads((ROOT/path).read_text())
def verify_assets():
    out={}
    for a in load('assets/manifest.json'):
        f=(ROOT/a['path']).resolve()
        assert f.is_relative_to(ROOT/'assets') and f.is_file()
        assert hashlib.sha256(f.read_bytes()).hexdigest()==a['sha256']
        assert a['id'] not in out
        out[a['id']]=a
    return out

def compile_block(assessment, assets):
    bindings=load('production/engine-bindings.json'); flavor=load('production/flavors.json')
    fps=flavor['fps']; cursor=0; result=[]
    for slot in flavor['slots']:
        n=slot['duration_seconds']*fps; assert slot['start_second']*fps==cursor
        k=slot['product_id']; contract=bindings[k]
        if k in ('conditions','briefing'):
            scene={'template':contract['template'],'icon':contract['icon'],'fields':assessment,'mode':'synthetic_assessment'}
        elif k in ('station-id','continuity','up-next'):
            scene={'template':contract['template'],'icon':contract['icon'],'fields':{'station':'PacketWeather','label':'SYNTHETIC TEST'},'mode':'local'}
        else:
            scene={'template':'continuity.source_status','icon':'mosaic.unknown','fields':{'label':'No approved fixture for '+k},'mode':'fallback'}
        assert scene['icon'] in assets
        result.append(dict(product=k,start_frame=cursor,end_frame=cursor+n,start_sample=cursor*1600,end_sample=(cursor+n)*1600,scene=scene)); cursor+=n
    assert cursor==18000
    return result

if __name__=='__main__':
    spec=importlib.util.spec_from_file_location('impact', ROOT/'intelligence/impact-reference.py'); m=importlib.util.module_from_spec(spec); spec.loader.exec_module(m)
    a=verify_assets(); fixtures=load('intelligence/impact-fixtures-v0.7.json'); case=next(x for x in fixtures if x['id']=='cryptography_undisclosed'); assessment=m.assess(case['input']); assert assessment==case['expected']
    r=compile_block(assessment,a); assert r==compile_block(assessment,a)
    for s in r:
        assert s['end_sample']-s['start_sample']==1600*(s['end_frame']-s['start_frame'])
        if s['scene']['mode']=='synthetic_assessment': assert s['scene']['fields']['current_conditions']=='no_widespread_harm_established' and s['scene']['fields']['threat_outlook']=='watch'
    (ROOT/'production/example-rundown.json').write_text(json.dumps({'synthetic':True,'asset_approval':'development only','slots':r},indent=2)+'\n')
    print(f'{len(a)} asset hashes verified; {len(r)} slots; 18000 frames; 28800000 samples/channel; deterministic repeat; synthetic cryptography binding preserved')
