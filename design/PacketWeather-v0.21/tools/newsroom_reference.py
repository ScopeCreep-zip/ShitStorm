"""Offline reference for safe structured qualification and discovery. No network, no agent.
Free text is NEVER promoted to a severe impact claim. This is not a production parser.
"""
import copy, re, unicodedata, datetime as dt, json, statistics
from collections import defaultdict, deque
from reference import ROOT,load,check,timestamp,digest,normalize,ASOF
from impact_model import assess
RULES=load('intelligence/evidence-rules.json')['structured_rules']
POL=load('intelligence/impact-policy.json')
PRED=list(load('contracts/impact-vector.schema.json')['properties']['predicates']['properties'])
DIMS=list(POL['effect_classes'])

def empty_vector(event,scope,asof):
    return {'version':1,'event_id':event,'scope':scope,'region_id':None,'as_of':asof,'conflicts':dict.fromkeys(['conditions','outlook','preparedness','strategic'],False),'predicates':dict.fromkeys(PRED),'dimensions':{d:{'potential':[],'realized':[]} for d in DIMS},'qualified_exposure':{'value':'unknown','evidence_ids':[],'known_at':asof,'valid_until':iso(timestamp(asof)+dt.timedelta(days=1))},'practical_feasibility':{'value':'unknown','evidence_ids':[],'known_at':asof,'valid_until':iso(timestamp(asof)+dt.timedelta(days=1))},'preparedness':[],'strategic':[]}

def iso(t):return t.isoformat().replace('+00:00','Z')
def qualifies(o,asof):
    check('intelligence/observation.schema.json',o)
    t=o.get('published_at') or o.get('observed_at'); rule=RULES.get(o['kind'],{})
    if not t or timestamp(o['received_at'])>timestamp(asof) or timestamp(t)>timestamp(asof):return None
    if rule.get('sources') and o['source_id'] not in rule['sources']:return None
    end=timestamp(t)+dt.timedelta(hours=rule.get('fresh_hours',24))
    known=max(timestamp(t),timestamp(o['received_at']))
    if not known<=timestamp(asof)<end:return None
    return {'evidence_ids':[o['digest']],'known_at':iso(known),'valid_until':iso(end)}

def structured_vector(records,event,scope,asof):
    v=empty_vector(event,scope,asof)
    for o in records:
        q=qualifies(o,asof)
        if q is None:continue
        p=o['payload'];k=o['kind']
        if k=='kev' and p['cve']==event:
            # Catalog membership is a credible hazard, not a contemporaneous observation of exploitation.
            v['predicates']['credible_hazard']=q
    check('contracts/impact-vector.schema.json',v)
    return v

def clean(s):
    # Discovery only: remove markup-looking tokens, controls and bidi. Production feed parser handles HTML separately.
    s=unicodedata.normalize('NFKC',s or '')[:4096]
    return ''.join(c if unicodedata.category(c) not in ('Cc','Cf','Cs') else ' ' for c in s)

def tokens(s):return set(re.findall(r'[a-z0-9]{2,}',clean(s).lower()))-{'the','and','with','from','that','this','for','has','was','are','not','no'}
def similarity(a,b):
    u=tokens(a);v=tokens(b);return len(u&v)/len(u|v) if u|v else 0

def discover(records,asof):
    items=[]
    for o in records:
        if o['kind']!='news' or qualifies(o,asof) is None:continue
        p=o['payload'];s=clean(p['title']+' '+(p.get('excerpt') or ''))
        items.append({'observation_id':o['digest'],'source_id':o['source_id'],'at':o['published_at'],'title':clean(p['title']),'ids':sorted(set(re.findall(r'\bCVE-\d{4}-\d{4,19}\b',s.upper()))),'negation_or_uncertainty':bool(re.search(r'\b(?:no|not|never|may|might|could|alleged|unconfirmed|suspected|potential|unknown)\b',s,re.I)),'authority':'discovery_only','independence':'unknown','claim_ids':[]})
    # Candidate links only; no transitive merge or independent corroboration.
    links=[]
    for i,a in enumerate(items):
        for b in items[i+1:]:
            if abs((timestamp(a['at'])-timestamp(b['at'])).total_seconds())<=48*3600 and (set(a['ids'])&set(b['ids']) or similarity(a['title'],b['title'])>=0.65):links.append([a['observation_id'],b['observation_id']])
    return {'items':items,'candidate_links':links,'qualified_claims':[]}

def dependencies(root,edges,asof,max_depth=4,max_nodes=500):
    """Potential reach, not victims. Only reviewed applicable dated edges; unknown edges remain explicit."""
    t=timestamp(asof);by=defaultdict(list)
    for e in edges:
        if e['evidence_ids'] and timestamp(e['known_at'])<=t<timestamp(e['valid_until']):by[e['upstream']].append(e)
    visited={root};q=deque([(root,0)]);unknown=[];truncated=False;proof=[]
    while q:
        u,d=q.popleft()
        for e in sorted(by[u],key=lambda e:(e['downstream'],e['relationship'])):
            if e['applicability']!='established':
                if e['applicability']=='unknown':unknown.append(e)
                continue
            if e['downstream'] in visited:continue
            if d>=max_depth or len(visited)>=max_nodes:truncated=True;continue
            visited.add(e['downstream']);q.append((e['downstream'],d+1));proof.extend(e['evidence_ids'])
    return {'potential_entities':sorted(visited-{root}),'unknown_edges':unknown,'truncated':truncated,'evidence_ids':sorted(set(proof)),'realized_population':None}

def baseline(points,value,*,min_samples=8):
    """Comparable already-filtered historical values only. Robust descriptive anomaly, not severity."""
    xs=[float(x) for x in points if x is not None]
    if len(xs)<min_samples or value is None:return {'state':'unknown','n':len(xs)}
    median=statistics.median(xs);mad=statistics.median(abs(x-median) for x in xs)
    return {'state':'observed','n':len(xs),'median':median,'mad':mad,'robust_z':None if mad==0 else .67448975*(value-median)/mad,'delta':value-median,'severity':None}

if __name__=='__main__':
    records=normalize();event=next(o['payload']['cve'] for o in records if o['kind']=='kev');v=structured_vector(records,event,'enterprise',ASOF);r=assess(v)
    assert r['preview']=={'current_conditions':'unknown','threat_outlook':'watch'},r
    no_kev=[x for x in records if x['kind']!='kev'];assert assess(structured_vector(no_kev,event,'enterprise',ASOF))['preview']['threat_outlook']=='unknown'
    assert assess(structured_vector(records,event,'enterprise','2026-12-11T00:00:00Z'))['preview']['threat_outlook']=='unknown'
    n=discover(records,ASOF);assert len(n['items'])==1 and not n['qualified_claims']
    e={'upstream':'library','downstream':'application','relationship':'software','evidence_ids':['fixture-edge'],'known_at':'2026-12-08T00:00:00Z','valid_until':'2026-12-10T00:00:00Z','applicability':'established'}
    cycle={**e,'upstream':'application','downstream':'library'};u={**e,'downstream':'unverified','applicability':'unknown'}
    graph=dependencies('library',[e,cycle,u],ASOF);assert graph['potential_entities']==['application'] and graph['realized_population'] is None and len(graph['unknown_edges'])==1
    assert baseline([1]*9,2)['robust_z'] is None and baseline([1,2],2)['state']=='unknown'
    (ROOT/'fixtures/expected/structured-evidence.json').write_text(json.dumps({'vector':v,'assessment':r,'newsroom':n,'dependency':graph,'baseline':baseline([1,2,2,3,3,3,4,5],9)},indent=2)+'\n')
    print('Structured evidence: KEV watch only, no current harm; no KEV no watch; stale evidence expires; news cannot qualify; dependency cycle/unknown handling; baseline abstention passed.')
