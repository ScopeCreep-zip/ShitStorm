"""Offline integration fixtures only; never authorize transmission."""
from reference import build,load,page,ASOF,EXPIRY,ROOT,check
from impact_model import assess,order_scope
from presentation_reference import compile_slot,InvalidPlan,normalize_speech,ASSETS,CATALOG
import copy,json

def save(name,v): (ROOT/'fixtures/expected'/name).write_text(json.dumps(v,indent=2,ensure_ascii=False)+'\n')
cases=load('fixtures/historical/impact-cases.json')['cases']; results={}
for c in cases:
 r=assess(c['input']); assert all(r[k]==v for k,v in c['expected'].items()),c['id'];assert not r['public_label_projection']['authorized'];assert 'severe' not in r['public_label_projection']['current_conditions'] and 'severe' not in r['public_label_projection']['threat_outlook'];assert not r['media_used'];results[c['id']]=r
 v=copy.deepcopy(c['input']);v['preparedness']=[];v['strategic']=[];assert assess(v)['preview']==r['preview']
save('impact-results.json',results)
print(f'{len(cases)} qualitative case expectations and {len(cases)} preparedness/strategy independence tests passed; not historical replay')
b=build();pub=b['publication'];
for cid,txt in [('product','TEST: Fixture application'),('action','TEST: Follow applicable migration guidance.'),('strategy','TEST: Significant long-term implications.'),('region','TEST: Synthetic region'),('status','TEST: Connectivity observation unavailable.'),('metric','TEST: Synthetic coverage share.'),('point1','TEST: Coverage share 3.2 percent.'),('point2','TEST: Observation unavailable.'),('headline','TEST: Fictional news report.'),('body','TEST: No practical compromise established.'),('crypto-current','TEST: Widespread operational compromise has not been established.'),('crypto-outlook','TEST: Elevated watch; practical feasibility remains uncertain.')]:
 c=copy.deepcopy(pub['claims'][0]);c.update(claim_id=cid,text=txt);pub['claims'].append(c)
item=copy.deepcopy(next(r['page']['payload']['items'][0] for r in b['rundown'] if r['actual_product']=='conditions'));item.update(action_claim_ids=['action'],strategic_claim_ids=['strategy'])
pts=[{'at':'2026-12-09T01:00:00Z','value':3.2,'claim_id':'point1'},{'at':'2026-12-09T02:00:00Z','value':None,'claim_id':'point2'}];region={'region_id':'fixture','region_label_claim_id':'region','status_claim_id':'status','metric_label':'Connectivity','unit':'percent','points':pts,'coverage':'partial'};advisory={'title_claim_id':'headline','body_claim_ids':['body'],'action_claim_ids':['action']};brief={'headline_claim_id':'headline','body_claim_ids':['body'],'scope':'enterprise'};media={'topic':'Fixture topic','metric_claim_id':'metric','points':pts};trend={'metric':'Fixture series','unit':'percent','points':pts}
pages={r['actual_product']:r['page'] for r in b['rundown']};pages.update({p:page(p,x) for p,x in {'conditions':{'items':[item]},'briefing':{'items':[item],'advisory_claim_ids':['kev'],'recap_claim_ids':['body']},'radar':region,'regional':region,'patch':{'items':[{'product_claim_id':'product','version_claim_id':None,'action_claim_id':'action','date_claim_id':None}]},'consumer':advisory,'education':advisory,'news':brief,'media':media,'trends':trend,'feature':{'mode':'strategic','payload':brief},'bulletin':{'headline_claim_id':'headline','action_claim_ids':['action'],'scope':'enterprise','valid_until':EXPIRY},'correction':{'previous_publication_id':'old-fixture','previous_revision':1,'replacement_claim_id':'body'}}.items()})
def verify(plan):
 cursor=plan['start_frame']
 for p in plan['pages']:
  assert p['start_frame']==cursor and p['start_sample']==cursor*1600;cursor=p['end_frame'];assert p['end_sample']==cursor*1600
  assert [n['z'] for n in p['nodes']]==sorted(n['z'] for n in p['nodes']);
  for n in p['nodes']:
   x,y,w,h=n['rect'];assert x>=0 and y>=0 and w>=0 and h>=0 and x+w<=1920 and y+h<=1080,n
   if n['op']=='sprite':assert ASSETS[n['asset_id']]['sha256']==n['asset_sha256']
  assert set(p['claim_ids'])=={c for s in p['narration']['speech_parts'] for c in s['claim_ids']};assert p['narration']['mode']=='silence' and p['music']['mode']=='silence'
 assert cursor==plan['end_frame'];assert not plan['actual_rendered_frames'] and not plan['actual_synthesized_samples'];return plan
plans={p:verify(compile_slot(pages[p],pub,0,CATALOG[p]['duration_seconds']*30,ASOF)) for p in CATALOG};assert len(plans)==17
for m,p in [('media',media),('trends',trend),('regional',region),('education',advisory),('strategic',brief)]:verify(compile_slot(page('feature',{'mode':m,'payload':p}),pub,0,1800,ASOF))
save('full-production-plans.json',plans)
full=[verify(compile_slot(r['page'],pub,r['start_frame'],r['duration_frames'],ASOF)) for r in b['rundown']];assert full[0]['start_frame']==0 and full[-1]['end_frame']==18000
assert all(a['end_frame']==b['start_frame'] for a,b in zip(full,full[1:]));save('layered-rundown.json',full)
r=results['crypto-undisclosed'];item.update(**r['preview'],condition_claim_id='crypto-current',outlook_claim_id='crypto-outlook');crypto=verify(compile_slot(page('conditions',{'items':[item]}),pub,0,1560,ASOF));save('cryptography-production-plan.json',{'notice':'Synthetic design demonstration only; not a current report or actual source evidence.','assessment':r,'plan':crypto});assert len(crypto['pages'])==4
for field,val in [('revision',2),('expires_at','2026-12-09T03:00:01Z')]:
 bad=copy.deepcopy(pages['conditions']);bad[field]=val
 try:compile_slot(bad,pub,0,1560,ASOF)
 except InvalidPlan:pass
 else:raise AssertionError(field)
print('17/17 product families, 5 feature routes, 11 clock slots and 4-page cryptography fixture passed structural checks; 0 rendered frames, 0 synthesized samples')
