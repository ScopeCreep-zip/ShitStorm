"""Checks static consistency, not production behavior."""
import csv, json, hashlib, re
from pathlib import Path
from urllib.parse import urlparse
from string import Formatter
R=Path(__file__).resolve().parent
load=lambda n:json.loads((R/n).read_text())
active=lambda p:'research-reference' not in p.relative_to(R).parts
for p in R.rglob('*.json'):
    if active(p):json.loads(p.read_text())
print('Active JSON parses')
p=load('production/products.json')['products'];by={x['id']:x for x in p};assert len(by)==len(p)==17
f=load('production/flavors.json');t=load('production/transmission-profile.json');n=load('production/narration/catalog.json');m=load('production/music/policy.json');r=load('config/runtime-profile.json');q=load('intelligence/impact-policy.json');src=load('intelligence/source-registry.json')['sources'];a=load('assets/manifest.json')
assert set(n)-{'fallback'}==set(by)
assert len({x['id'] for v in n.values() for x in v})==sum(map(len,n.values()))
for v in n.values():
    for x in v:assert set(x['fields'])=={field for _,field,_,_ in Formatter().parse(x['text']) if field is not None},x['id']
assert all(x['provenance_contract']['required_for_external_or_derived_claims'] for x in p)
cursor=0
for s in f['slots']:
    assert s['start_second']==cursor and by[s['product_id']]['duration_seconds']==s['duration_seconds'] and by[s['product_id']]['fallback']==s['fallback']
    cursor+=s['duration_seconds']
assert cursor==600 and next(s for s in f['slots'] if s['product_id']=='briefing')['start_second']==480
assert set(f['feature_rotation'])=={'media','trends','regional','education','strategic'}
assert sum(f['briefing_parts_seconds'])==by['briefing']['duration_seconds']
assert f['fps']==t['fps_num']==30 and t['fps_den']==1 and t['width']==1920 and t['height']==1080 and t['sample_rate']==48000
assert m['sample_rate']==t['sample_rate'] and m['channels']==t['channels'] and m['stream_lufs']==t['stream_lufs']==-18 and m['true_peak_dbtp']==t['stream_max_dbtp']==-2
assert m['severity_controls_music'] is False
print(f'17 product families, {len(f["slots"])} clock slots, {cursor*f["fps"]} frames, {cursor*t["sample_rate"]} samples/channel; audio profile and fallback agreement')
assert len(src)==48==len({x['id'] for x in src}) and all(not x['live_enabled'] for x in src)
for x in src:
    u=urlparse(x['url']);assert u.scheme=='https' and x['allowed_origin']==f'{u.scheme}://{u.netloc}' and x['poll_minutes']>0,x['id']
assert q['media_allowed_in_classifier'] is False and q['public_severe_labels_enabled'] is False and q['numeric_thresholds'] is None
assert load('config/release-gates.json')['production_allowed'] is False
assert load('intelligence/publication-provenance.schema.json')['properties']['policy_version']['const']==load('intelligence/provenance-policy.json')['version']
print('48 source candidates disabled; independent CICM outputs; matching provenance version')
ids=set()
for x in a:
    path=(R/x['path']).resolve();assert path.is_relative_to(R/'assets') and path.is_file() and hashlib.sha256(path.read_bytes()).hexdigest()==x['sha256']
    assert x['id'] not in ids;ids.add(x['id'])
assert len(ids)==20 and all(x['development_icon'] in ids for x in p)
assert len(load('production/music/catalog.json')['tracks'])==14
voice=load('production/narration/voice-acceptance-policy.json');assert voice['approved_voice'] is None
assert hashlib.sha256((R/'production/narration'/voice['corpus_file']).read_bytes()).hexdigest()==voice['corpus_sha256']
assert (R/'production/narration/audition.txt').read_text().strip().split('\n\n') == [x['text'] for x in load('production/narration/audition.json')]
assert sum(r['budgets']['disk_gb_decimal'].values())==r['host']['primary_ssd_gb']==250
print('20 asset digests, candidate icon references, 14 music candidates, audition corpus hash, 250 GB budget verified')
for name in ['intelligence/observation.schema.json','intelligence/publication-provenance.schema.json']:
    try:
        import jsonschema
    except ImportError:break
    jsonschema.Draft202012Validator.check_schema(load(name));print('Schema syntax valid:',name)
controls=list(csv.DictReader((R/'security-controls.csv').open()));assert len({x['project_id'] for x in controls})==len(controls) and all(x['status']=='planned' for x in controls)
print(len(controls),'unique planned controls (not verified compliance)')
for p in R.glob('*.md'):
    for dest in re.findall(r'\]\(([^ )]+)\)',p.read_text()):
        if '://' not in dest and not dest.startswith('#'):assert (p.parent/dest.split('#')[0]).exists(),(p.name,dest)
print('Active Markdown relative links resolve')

visual=load('references/visual/manifest.json')
ref_ids={x['id'] for x in visual['references']}
assert len(ref_ids)==len(visual['references'])
assert set(visual['product_mapping'])==set(by)
for v in visual['product_mapping'].values():assert v['references'] and set(v['references'])<=ref_ids
for x in visual['references']:
    assert x['usage']=='reference_only' and x['id'] not in ids
    if x['local_file']:assert (R/x['local_file']).is_file()
    else:assert urlparse(x['image_url']).scheme=='https'
print(f'Visual reference manifest: {len(ref_ids)} references, {len(by)} mapped product families; remote URL syntax only, not offline image availability')
