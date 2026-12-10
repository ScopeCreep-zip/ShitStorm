"""Offline synthetic semantic acceptance reference, never a production publisher.
No network, no process control, no runtime credentials. All fixture outputs are test-only.
"""
from pathlib import Path
import json, csv, hashlib, sqlite3, re, copy, io, datetime as dt
from email.utils import parsedate_to_datetime
from xml.etree import ElementTree as ET
from jsonschema import Draft202012Validator, FormatChecker
ROOT=Path(__file__).resolve().parent.parent
ASOF='2026-12-09T03:00:00Z'; EXPIRY='2026-12-10T00:00:00Z'
def load(path): return json.loads((ROOT/path).read_text())
def canonical(x):return json.dumps(x,sort_keys=True,ensure_ascii=False,separators=(',',':'),allow_nan=False)
def digest(x):return hashlib.sha256(canonical(x).encode()).hexdigest()
def check(path,x): Draft202012Validator(load(path),format_checker=FormatChecker()).validate(x)
def timestamp(x):return dt.datetime.fromisoformat(x.replace('Z','+00:00'))
REG={s['id']:s for s in load('intelligence/source-registry.json')['sources']}
FIX=ROOT/'fixtures/acquisition'
def obs(source,kind,native,payload,published=None,observed=None,effective=None):
    core={'source_id':source,'record_id':native,'kind':kind,'published_at':published,'observed_at':observed,'effective_date':effective,'event_at':None,'payload':payload}
    h=digest(core);o={'schema_version':2,'revision':h,'digest':h,'received_at':ASOF,**core};check('intelligence/observation.schema.json',o);return o

def normalize():
    out=[];k=load('fixtures/acquisition/kev.json');assert k['count']==len(k['vulnerabilities'])
    for r in k['vulnerabilities']:
        out.append(obs('kev','kev',r['cveID'],{'cve':r['cveID'],'catalog_version':k['catalogVersion'],'date_added':r['dateAdded'],'vendor':r['vendorProject'],'product':r['product'],'name':r['vulnerabilityName'],'required_action':r['requiredAction'],'due_date':r.get('dueDate'),'ransomware_use':'known' if r.get('knownRansomwareCampaignUse')=='Known' else 'unknown'},published=k['dateReleased'],effective=r['dateAdded']))
    lines=(FIX/'epss.csv').read_text().splitlines();header=dict(s.split(':',1) for s in lines[0].removeprefix('#').split(','));day=header['score_date'][:10]
    for r in csv.DictReader(lines[1:]):out.append(obs('epss','epss',r['cve']+':'+day,{'cve':r['cve'],'probability':float(r['epss']),'percentile':float(r['percentile']),'score_date':day,'model_version':header['model_version']},published=header['score_date'],effective=day))
    r=load('fixtures/acquisition/cve-record.json');m=r['cveMetadata'];c=r['containers']['cna'];a=[]
    for p in c.get('affected',[]):
        for v in p.get('versions',[]):a.append({'ecosystem':None,'vendor':p.get('vendor'),'product':p['product'],'version_text':v['version'],'status':v['status'],'fixed_version':None})
    out.append(obs('cve','vulnerability',m['cveId'],{'id':m['cveId'],'aliases':[],'state':m['state'].lower(),'description':next((x['value'] for x in c.get('descriptions',[]) if x['lang']=='en'),None),'affected':a,'severity':[],'references':[]},published=m['datePublished']))
    r=load('fixtures/acquisition/nvd.json');assert r['totalResults']==len(r['vulnerabilities']) and r['startIndex']==0
    for w in r['vulnerabilities']:
        c=w['cve'];scores=[]
        for key in ('cvssMetricV40','cvssMetricV31','cvssMetricV30','cvssMetricV2'):
            for x in c.get('metrics',{}).get(key,[]):d=x['cvssData'];scores.append({'system':'CVSS '+d['version'],'score':d['baseScore'],'vector':d.get('vectorString'),'assessor':x['source']})
        out.append(obs('nvd','vulnerability',c['id'],{'id':c['id'],'aliases':[],'state':'published','description':next((x['value'] for x in c['descriptions'] if x['lang']=='en'),None),'affected':[],'severity':scores,'references':[]},published=c['published']))
    # This intentionally parses only a tiny, trusted fixture; not a production XML parser.
    raw=(FIX/'rss.xml').read_bytes();assert b'<!DOCTYPE' not in raw.upper() and b'<!ENTITY' not in raw.upper()
    for x in ET.fromstring(raw).findall('./channel/item'):
        title=x.findtext('title');link=x.findtext('link');native=x.findtext('guid');out.append(obs('bleeping','news',native,{'native_id':native,'title':title,'excerpt':x.findtext('description'),'url':link,'cves':re.findall(r'CVE-\d{4}-\d{4,19}',title),'content_class':'unknown'},published=parsedate_to_datetime(x.findtext('pubDate')).isoformat().replace('+00:00','Z')))
    r=load('fixtures/acquisition/statuspage.json')
    for x in r['incidents']:
        out.append(obs('npm','outage',x['id'],{'incident_id':x['id'],'provider':r['page']['name'],'title':x['name'],'state':x['status'],'components':[v['name'] for v in x['components']],'region_ids':[],'observed_impact':None,'cause':None,'url':x['shortlink'],'update_at':x['updated_at']},observed=x['updated_at']))
    return out

def initdb(name):
    c=sqlite3.connect(':memory:');c.executescript((ROOT/f'sql/001-{name}.sql').read_text());return c

def store(db,records):
    with db:
        for o in records:
            db.execute('INSERT OR IGNORE INTO observation VALUES (?,?,?,?,?,?,?,?,?)',(o['digest'],o['source_id'],o['record_id'],o['digest'],o['kind'],o['received_at'],o['published_at'],o['observed_at'],canonical(o)))
            v=o['payload'];ids=[]
            if o['kind'] in ('kev','epss'):ids=[v['cve']]
            elif o['kind']=='vulnerability':ids=[v['id']]
            elif o['kind']=='news':ids=v['cves'] # discovery edge, not supporting evidence
            elif o['kind']=='outage':ids=[o['source_id']+':'+v['incident_id']]
            for key in ids:
                db.execute('INSERT OR IGNORE INTO entity VALUES (?,?,?)',(key,'cve' if key.startswith('CVE-') else 'incident',key))
                db.execute('INSERT OR IGNORE INTO entity_observation VALUES (?,?)',(key,o['digest']))

def assessment_input(**kwargs):
    a={'scope':'enterprise','as_of':ASOF,'conflict':False,'predicates':{k:None for k in load('contracts/assessment-input.schema.json')['properties']['predicates']['properties']},'urgency_claim_ids':[],'strategic_claim_ids':[]}
    for k,v in kwargs.items():
        if k in a['predicates']:a['predicates'][k]=v
        else:a[k]=v
    return a

def classify(a):
    check('contracts/assessment-input.schema.json',a)
    def valid(k):
        v=a['predicates'][k];return v is not None and timestamp(a['as_of'])<timestamp(v['valid_until'])
    current='unknown';outlook='unknown'
    if not a['conflict']:
        for pred,label in [('recovery','recovering'),('observed_harm','localized_incident'),('review_no_broad_harm','no_widespread_harm_established'),('coverage_complete','no_new_reports')]:
            if valid(pred):current=label;break
        for pred,label in [('confirmed_activity','scoped_warning'),('official_warning','scoped_warning'),('credible_hazard','watch'),('research','research_advisory')]:
            if valid(pred):outlook=label;break
    return {'scope':a['scope'],'current_conditions':current,'threat_outlook':outlook,'action_claim_ids':a['urgency_claim_ids'],'strategic_claim_ids':a['strategic_claim_ids']}

def make_claim(db,entity,claim_id,text,records,domain):
    # Fixture-only deterministic source selection. Source permissions are not bypassed in production.
    ranks=load('intelligence/provenance-policy.json')['authority_domains'][domain]; eligible=[o for o in records if o['source_id'] in ranks and timestamp(o['received_at'])<=timestamp(ASOF) and (o['published_at'] or o['observed_at']) and timestamp(o['published_at'] or o['observed_at'])<=timestamp(ASOF)]
    eligible.sort(key=lambda o:(ranks.index(o['source_id']),-timestamp(o['published_at'] or o['observed_at']).timestamp(),o['digest']))
    if not eligible:return None
    evid=[];credits=[]
    for o in eligible:
        sid=o['source_id'];e=digest({'obs':o['digest'],'predicate':domain,'entity':entity});evid.append(e);t=o['published_at'] or o['observed_at'];att=REG[sid]['attribution'];credit={'source_id':sid,'display_name':'TEST '+att['display_name'],'spoken_name':'Test '+att['spoken_name'],'evidence_id':e,'evidence_time':t,'retrospective':False,'public_url':REG[sid]['url']};credits.append(credit)
        db.execute('INSERT OR IGNORE INTO evidence VALUES (?,?,?,?,?,?,?,?,?)',(e,o['digest'],entity,domain,canonical(o['payload']),sid,t,EXPIRY,None))
    db.execute('INSERT OR IGNORE INTO claim VALUES (?,?,?,?,?,?)',(claim_id,entity,'external',text,'attributed',ASOF))
    for e in evid:db.execute('INSERT OR IGNORE INTO claim_evidence VALUES (?,?)',(claim_id,e))
    return {'claim_id':claim_id,'text':text,'kind':'external','evidence_ids':evid,'credits':credits[:2],'verification_status':'attributed','derived_by':None}

def local_claim(id,text):return {'claim_id':id,'text':text,'kind':'local','evidence_ids':[],'credits':[],'verification_status':'local','derived_by':None}

def page(product,payload,local=False):
    p={'schema_version':1,'product_id':product,'publication_id':None if local else 'synthetic-001','revision':None if local else 1,'expires_at':None if local else EXPIRY,'payload':payload};check('contracts/product-page.schema.json',p);return p

def build():
    records=normalize(); db=initdb('intelligence');store(db,records);store(db,records);assert db.execute('select count(*) from observation').fetchone()[0]==len(records)
    entity='CVE-2099-9001';linked=[json.loads(r[0]) for r in db.execute('select envelope from observation join entity_observation on observation.id=observation_id where entity_id=? order by observation.source_id',(entity,))]
    claims=[]
    for cid,text,domain,src in [('cve-name','TEST: Fixture Application, fictional advisory','affected_versions','cve'),('kev','TEST: Listed in fixture KEV catalog on December 9; not exploitation onset.','known_exploitation','kev'),('cvss','TEST: Fixture CVSS 3.1 score 8.1.','severity','nvd'),('epss','TEST: Fixture EPSS 3.2 percent for December 9, model v2026.06.15.','probability','epss')]:
        claims.append(make_claim(db,entity,cid,text,[o for o in linked if o['source_id']==src],domain))
    # Neither a KEV addition nor an EPSS score establishes present-day harm or active scope.
    a=classify(assessment_input());claims+= [local_claim('condition-unknown','TEST: Current consequences cannot be established from available observations.'),local_claim('outlook-unknown','TEST: Current threat scope is unknown.')]
    pub={'publication_id':'synthetic-001','revision':1,'policy_version':load('intelligence/provenance-policy.json')['version'],'assessment_time':ASOF,'claims':claims};check('intelligence/publication-provenance.schema.json',pub)
    pubdb=initdb('publication');pubdb.execute('insert into publication values (?,?,?,?,?,?)',(pub['publication_id'],1,ASOF,EXPIRY,canonical(pub),digest(pub)))
    item={**a,'coverage':'unknown','as_of':ASOF,'condition_claim_id':'condition-unknown','outlook_claim_id':'outlook-unknown'}
    pages={'station-id':page('station-id',{'message':'PACKETWEATHER — SYNTHETIC TEST ONLY'},True),'conditions':page('conditions',{'items':[item]}),'vulnerabilities':page('vulnerabilities',{'items':[{'cve':entity,'name_claim_id':'cve-name','kev_claim_id':'kev','severity_claim_id':'cvss','epss_claim_id':'epss','action_claim_id':None}]}),'up-next':page('up-next',{'next_product_id':'briefing','starts_at':'2026-12-09T03:08:00Z'},True),'briefing':page('briefing',{'items':[item],'advisory_claim_ids':['kev'],'recap_claim_ids':['condition-unknown']}),'continuity':page('continuity',{'message':'TEST — Current approved information unavailable.'},True)}
    rundown=[];fl=load('production/flavors.json');product={p['id']:p for p in load('production/products.json')['products']};cm={x['claim_id']:x for x in claims}
    def refs(x):
        if isinstance(x,dict):
            for k,v in x.items():
                if k.endswith('_claim_id') and v:yield v
                elif k.endswith('_claim_ids'):yield from v
                else:yield from refs(v)
        elif isinstance(x,list):
            for v in x:yield from refs(v)
    for s in fl['slots']:
        pid=s['product_id'];p=pages.get(pid);actual=pid if p else 'continuity';p=p or page('continuity',{'message':'TEST — '+('Current approved observations unavailable.' if s['fallback']=='source-status' else 'Next cybersecurity report coming up.')},True)
        cids=list(dict.fromkeys(refs(p['payload'])));assert all(c in cm for c in cids)
        start=s['start_second']*30;dur=s['duration_seconds']*30
        rundown.append({'scheduled_product':pid,'actual_product':actual,'fallback':None if actual==pid else s['fallback'],'template':product[actual]['template'],'asset_id':product[actual]['development_icon'],'start_frame':start,'duration_frames':dur,'start_sample':start*1600,'end_sample':(start+dur)*1600,'page':p,'claim_ids':cids,'display_claims':[cm[c]['text'] for c in cids],'speech':{'approved':False,'mode':'silence','sample_count':dur*1600},'credits':[cr for c in cids for cr in cm[c]['credits']]})
    assert sum(r['duration_frames'] for r in rundown)==18000
    assert rundown[-1]['end_sample']==28800000
    return {'notice':'SYNTHETIC TEST ONLY — NEVER BROADCAST','observations':records,'publication':pub,'rundown':rundown}

if __name__=='__main__':print(json.dumps(build(),indent=2,ensure_ascii=False))
