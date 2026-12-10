"""Offline structural and semantic acceptance tests; not production integration."""
from reference import *
from jsonschema.exceptions import ValidationError
from referencing import Registry, Resource
from referencing.jsonschema import DRAFT202012

def reject(path, data):
    try: check(path,data)
    except ValidationError: return
    raise AssertionError('unexpected acceptance '+path)

schemas=list((ROOT/'contracts').glob('*.schema.json'))+list((ROOT/'intelligence').glob('*.schema.json'))
for p in schemas: Draft202012Validator.check_schema(json.loads(p.read_text()))
print(f'{len(schemas)} JSON schemas pass metaschema checks')
for name in ['acquisition','intelligence','publication','playout']: initdb(name).close()
print('4 SQL migrations execute successfully in separate SQLite databases')
a=build(); assert a==load('fixtures/expected/offline-rundown.json')==build(); assert len(a['observations'])==6
print('6 synthetic provider inputs normalized; idempotent database insert, evidence join, deterministic golden rundown verified')
assert len(a['rundown'])==11 and sum(r['duration_frames'] for r in a['rundown'])==18000
assert all(r['start_sample']==r['start_frame']*1600 and r['speech']['mode']=='silence' for r in a['rundown'])
assert all(x['start_frame']+x['duration_frames']==y['start_frame'] for x,y in zip(a['rundown'],a['rundown'][1:]))
print('11 continuous slots; 18000 frames and 28800000 samples/channel; no synthesized or licensed media fabricated')
valid={'evidence_ids':['test-evidence'],'valid_until':EXPIRY}; expired={**valid,'valid_until':ASOF}
cases=[({},'unknown','unknown'),({'coverage_complete':valid},'no_new_reports','unknown'),({'review_no_broad_harm':valid},'no_widespread_harm_established','unknown'),({'observed_harm':valid},'localized_incident','unknown'),({'recovery':valid},'recovering','unknown'),({'research':valid},'unknown','research_advisory'),({'credible_hazard':valid},'unknown','watch'),({'confirmed_activity':valid},'unknown','scoped_warning'),({'official_warning':valid},'unknown','scoped_warning'),({'confirmed_activity':expired},'unknown','unknown'),({'confirmed_activity':valid,'conflict':True},'unknown','unknown'),({'potential_severe':valid,'realized_severe':valid},'unknown','unknown')]
for kw,c,o in cases:
    r=classify(assessment_input(**kw));assert (r['current_conditions'],r['threat_outlook'])==(c,o)
    r2=classify(assessment_input(**kw,urgency_claim_ids=['action'],strategic_claim_ids=['strategic']));assert (r2['current_conditions'],r2['threat_outlook'])==(c,o)
print('12 classification fixtures and 12 urgency/strategic independence checks pass')
bad=copy.deepcopy(a['observations'][0]);bad['payload']={};reject('intelligence/observation.schema.json',bad)
bad=copy.deepcopy(a['observations'][0]);bad['received_at']='not-a-date';reject('intelligence/observation.schema.json',bad)
reject('contracts/assessment-input.schema.json',assessment_input(media_attention=100))
print('3 malformed inputs rejected')
# Structural fixtures, not editorially approved publication examples.
s=load('contracts/product-page.schema.json')
def example(v):
    if '$ref' in v:return example(s['$defs'][v['$ref'].split('/')[-1]])
    if 'const' in v:return v['const']
    if 'enum' in v:return v['enum'][0]
    if 'anyOf' in v:return example(v['anyOf'][0])
    t=v.get('type')
    if t=='object':
        d={k:example(v['properties'][k]) for k in v.get('required',[])}
        for rule in v.get('allOf',[]):
            if all(d.get(k)==spec.get('const') for k,spec in rule['if']['properties'].items()):
                d.update({k:example(w) for k,w in rule['then']['properties'].items()})
        return d
    if t=='array':return [example(v['items']) for _ in range(v.get('minItems',0))]
    if t=='string' and 'pattern' in v:return 'CVE-2099-9001'
    if t=='string':return ASOF if v.get('format')=='date-time' else 'fixture'
    if t in ('number','integer'):return v.get('minimum',1)
    if t=='boolean':return False
    if t=='null':return None
    raise ValueError(v)
for rule in s['allOf']:
    pid=rule['if']['properties']['product_id']['const'];p=example(rule['then']['properties']['payload']);page(pid,p)
    reject('contracts/product-page.schema.json',{'schema_version':1,'product_id':pid,'publication_id':'fixture','revision':1,'expires_at':EXPIRY,'payload':{}})
print('17 product schema positive and 17 empty-payload rejection cases pass')
reg=Registry()
for p in schemas:
    reg=reg.with_resource('https://packetweather.invalid/'+str(p.relative_to(ROOT)),Resource.from_contents(json.loads(p.read_text()),default_specification=DRAFT202012))
ipc=load('contracts/ipc.schema.json');ipc['$id']='https://packetweather.invalid/contracts/ipc.schema.json'
v=Draft202012Validator(ipc,registry=reg,format_checker=FormatChecker());msg={'v':1,'request_id':'0'*32,'op':'submit_batch','body':{'batch_id':'fixture','source_id':'kev','records':[a['observations'][0]],'final_chunk':True,'chunk_index':0}};v.validate(msg);msg['body']['records'][0]['payload']={};assert not v.is_valid(msg)
print('IPC cross-schema reference and malformed batch rejection pass')
