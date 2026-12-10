"""Manually reviewed factual projection from a real dated public report; not a captured live response.
This tests the evidence-to-classifier-to-publication boundary without pretending to solve open-text verification.
"""
from reference import ROOT,load,check,digest
from newsroom_reference import empty_vector
from impact_model import assess
from presentation_reference import compile_slot
import json
SOURCE={'source_id':'historical.microsoft.2024-07-20','publisher':'Microsoft','url':'https://blogs.microsoft.com/blog/2024/07/20/helping-our-customers-through-the-crowdstrike-outage/','published_date':'2024-07-20','known_at':'2024-07-21T00:00:00Z','valid_until':'2024-07-22T00:00:00Z','basis':'Manual factual projection from public report inspected 2026-12-09; not a historical archive capture. Date-only cutoff conservatively assigned to following UTC day.','facts':{'affected_devices_estimate':8500000,'affected_population':'Windows devices','share_upper_percent_exclusive':1,'broad_economic_societal_effects_reported':True,'critical_service_dependencies_reported':True,'cause':'faulty software update'},'scope':'enterprise'}
ASOF=SOURCE['known_at'];END=SOURCE['valid_until']; eid=digest(SOURCE);common={'evidence_ids':[eid],'known_at':ASOF,'valid_until':END}
v=empty_vector('crowdstrike-2024-source-replay','enterprise',ASOF)
v['predicates']['observed_harm']=common
# Deliberate editorial translation of published aggregate evidence; never read effect enum from feed.
v['dimensions']['direct_reach']['realized']=[{**common,'claim_id':'affected','effect':'ecosystem_scope','valid_from':ASOF,'confidence':'moderate','basis':'primary_observation','description':'Microsoft estimated 8.5 million affected Windows devices.','quantity':{'lower':8500000,'upper':8500000,'unit':'devices','denominator':None,'denominator_unit':None,'population_definition':'Microsoft estimate, not exact count; Windows devices affected by faulty update'}}]
v['dimensions']['economic_consequences']['realized']=[{**common,'claim_id':'economic','effect':'documented_cross_sector_economic_disruption','valid_from':ASOF,'confidence':'high','basis':'reviewed_analysis','description':'Microsoft described broad societal and economic effects on an ecosystem serving critical services.','quantity':None}]
r=assess(v);assert r['preview']['current_conditions']=='severe_observed';assert r['preview']['threat_outlook']=='unknown';assert not r['public_label_projection']['authorized']
credit={'source_id':SOURCE['source_id'],'display_name':'Microsoft | report of July 20, 2024','spoken_name':'Microsoft','evidence_id':eid,'evidence_time':'2024-07-20T00:00:00Z','retrospective':False,'public_url':SOURCE['url']}
def claim(cid,txt,derived=False):return {'claim_id':cid,'text':txt,'kind':'derived' if derived else 'external','evidence_ids':[eid],'credits':[credit],'verification_status':'derived' if derived else 'attributed','derived_by':'PacketWeather CICM qualitative historical preview' if derived else None}
claims=[claim('affected','Microsoft estimated 8.5 million affected Windows devices, under one percent of Windows machines.'),claim('impact','Broad economic and societal disruption was reported.'),claim('derived','PacketWeather historical assessment: severe observed consequences, not evidence of malicious activity.',True)]
publication={'publication_id':'historical-crowdstrike-qa','revision':1,'policy_version':load('intelligence/provenance-policy.json')['version'],'assessment_time':ASOF,'claims':claims};check('intelligence/publication-provenance.schema.json',publication)
# Use a news desk report with a factual headline and one separately attributed consequence page. No live condition claim.
page={'schema_version':1,'product_id':'news','publication_id':publication['publication_id'],'revision':1,'expires_at':END,'payload':{'headline_claim_id':'affected','body_claim_ids':['impact','derived'],'scope':'enterprise'}}
plan=compile_slot(page,publication,0,1800,ASOF)
for p in plan['pages']:
    for node in p['nodes']:
        if node['op']=='crawl':node['text']='HISTORICAL REPLAY • JULY 2024 • DEVELOPMENT PREVIEW'
        if node['op']=='text' and node['layer']=='title_and_provenance' and node['rect']==load('production/layouts.json')['regions']['title_text']:node['text']='HISTORICAL REPORT'+(' | CICM' if 'derived' in p['claim_ids'] else '')
    p['scene_digest']=digest({k:x for k,x in p.items() if k!='scene_digest'})
(ROOT/'fixtures/historical/microsoft-crowdstrike-source.json').write_text(json.dumps(SOURCE,indent=2)+'\n')
(ROOT/'fixtures/expected/historical-source-plan.json').write_text(json.dumps({'source':SOURCE,'vector':v,'assessment':r,'publication':publication,'plan':plan},indent=2)+'\n')
print('Real historical source projection: severe observed preview, threat outlook unknown, public authorization false; compiled',len(plan['pages']),'pages')
