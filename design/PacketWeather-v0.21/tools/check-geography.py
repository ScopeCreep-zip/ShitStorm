"""Actual map rendering checks against acquired offline dataset; all reports synthetic."""
from reference import build,page,ASOF,ROOT
from presentation_reference import compile_slot
from geography_reference import MAN,features,descriptor,render_map
from render_qa import render
import copy,json,hashlib
f=features();assert len(f)==177 and len([x for x in f if x['iso3']])==172
assert descriptor('iso3:DEU') and descriptor('iso3:EST') and not descriptor('iso3:FRA') and not descriptor('fixture') and not descriptor('iso3:ZZZ')
for region in ('iso3:DEU','iso3:EST','iso3:FJI','iso3:USA'):
    m=descriptor(region);im=render_map(region,1110,526,m['geometry_sha256']);assert im.size==(1110,526)
try:render_map('iso3:DEU',1110,526,'0'*64)
except ValueError:pass
else:raise AssertionError('digest must be checked')
b=build();pub=copy.deepcopy(b['publication']);base=pub['claims'][0]
for cid,txt in [('map-region','TEST: Germany'),('map-status','TEST: Connectivity observation unavailable.')]:
    c=copy.deepcopy(base);c.update(claim_id=cid,text=txt);pub['claims'].append(c)
payload={'region_id':'iso3:DEU','region_label_claim_id':'map-region','status_claim_id':'map-status','metric_label':'Connectivity','unit':'percent','points':[],'coverage':'unknown'}
results=[]
for prod in ('radar','regional'):
    plan=compile_slot(page(prod,payload),pub,0,1800,ASOF);p=plan['pages'][0];assert p['variant']=='map_scope';assert len([n for n in p['nodes'] if n['op']=='map_scope'])==1
    assert set(p['claim_ids'])=={x for s in p['narration']['speech_parts'] for x in s['claim_ids']}
    image=render(p,30,ASOF);dst=ROOT/'qa'/f'{prod}-map-QA.png';image.save(dst)
    results.append({'product':prod,'image':str(dst.relative_to(ROOT)),'sha256':hashlib.sha256(dst.read_bytes()).hexdigest(),'scope':'synthetic, no live telemetry','size':image.size})
    (ROOT/'fixtures'/'expected'/f'{prod}-map-plan.json').write_text(json.dumps(plan,indent=2)+'\n')
    bad=copy.deepcopy(payload);bad['region_id']='fixture';fallback=compile_slot(page(prod,bad),pub,0,1800,ASOF);assert fallback['pages'][0]['variant']=='map_text_fallback'
(ROOT/'qa'/'results'/'geography-qc.json').write_text(json.dumps({'features':len(f),'mapped_regions':172,'geometry_sha256':MAN['geometry_sha256'],'results':results,'tests':'4 region renders, 1 digest rejection, 2 integrated map renders, 2 unknown-region fallbacks; no live data or final visual approval'},indent=2)+'\n')
print('Natural Earth geometry verified; four regional raster tests, two production map pages and fallback checks passed.')
