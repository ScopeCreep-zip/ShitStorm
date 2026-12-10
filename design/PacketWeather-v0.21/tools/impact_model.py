"""CICM v0.16 offline reference: qualified evidence vectors to independent outputs.
This is a deterministic *qualitative* rules test, not a live evidence extractor,
validated empirical severity model, or permission to broadcast. No network.
"""
from reference import load, check, timestamp, digest

POLICY = load('intelligence/impact-policy.json')
SEVERITY_RANK = {'unknown':0,'negligible':1,'limited':2,'material':3,'severe':4}

def assess(vector):
    check('contracts/impact-vector.schema.json', vector)
    t = timestamp(vector['as_of'])
    def active(x):
        if not x or not x['evidence_ids']: return False
        known, end = timestamp(x['known_at']), timestamp(x['valid_until'])
        if end <= known: raise ValueError('invalid evidence validity')
        start = timestamp(x.get('valid_from', x['known_at']))
        if start >= end: raise ValueError('invalid evidence interval')
        return known <= t and start <= t < end
    pred = {k:v for k,v in vector['predicates'].items() if active(v)}
    valid_effects = {phase:[] for phase in ('potential','realized')}
    for dim, phases in vector['dimensions'].items():
        for phase, entries in phases.items():
            for e in entries:
                q = e['quantity']
                if q is not None:
                    lo,hi=q['lower'],q['upper']
                    if lo is None and hi is None: raise ValueError('quantity without a bound')
                    if lo is not None and hi is not None and lo>hi: raise ValueError('quantity bounds reversed')
                    if (q['denominator'] is None)!=(q['denominator_unit'] is None): raise ValueError('denominator/unit mismatch')
                    if q['unit']=='percent' and any(v is not None and v>100 for v in (lo,hi)): raise ValueError('percent out of range')
                    if q['denominator_unit']==q['unit'] and q['denominator'] is not None and hi is not None and hi>q['denominator']: raise ValueError('numerator exceeds same-unit population')
                if active(e):
                    valid_effects[phase].append({'dimension':dim,'effect':e['effect'],'grade':POLICY['effect_classes'][dim][e['effect']],**e})
    def severity(phase):
        qualifying=[e for e in valid_effects[phase] if e['dimension'] in POLICY['consequence_dimensions'] and e['confidence'] in ('high','moderate')]
        # High-confidence severe effects only. A moderate-confidence severe effect remains uncertain, not downgraded into an invented certainty.
        grade_candidates=[e['grade'] for e in qualifying if not(e['grade']=='severe' and e['confidence']!='high')]
        return max(grade_candidates,key=SEVERITY_RANK.get,default='unknown'),qualifying
    potential,potential_effects=severity('potential'); realized,realized_effects=severity('realized')
    exposure=active(vector['qualified_exposure']) and vector['qualified_exposure']['value']=='established'
    feasible=active(vector['practical_feasibility']) and vector['practical_feasibility']['value']=='established'
    conflict=vector['conflicts']; current='unknown'; outlook='unknown'; reason_current='insufficient_evidence'; reason_outlook='insufficient_evidence'
    if conflict['conditions']:
        reason_current='material_conditions_conflict';realized='unknown'
    elif 'observed_harm' in pred and realized=='severe':
        current='severe_observed';reason_current='affirmative_current_severe_consequence'
    else:
        for k,label in [('recovery','recovering'),('observed_harm','localized_incident'),('review_no_broad_harm','no_widespread_harm_established'),('coverage_complete','no_new_reports')]:
            if k in pred:current=label;reason_current=k;break
    if conflict['outlook']:
        reason_outlook='material_outlook_conflict';potential='unknown'
    elif ('confirmed_activity' in pred or 'official_warning' in pred) and 'credible_hazard' in pred and exposure and feasible and potential=='severe':
        outlook='severe_threat_warning';reason_outlook='qualified_exposure_feasibility_consequence_and_activity'
    else:
        for k,label in [('confirmed_activity','scoped_warning'),('official_warning','scoped_warning'),('credible_hazard','watch'),('research','research_advisory')]:
            if k in pred:outlook=label;reason_outlook=k;break
    def scoped_active(a): return a['scope']==vector['scope'] and active(a)
    actions=[] if conflict['preparedness'] else [a for a in vector['preparedness'] if scoped_active(a)]
    strategies=[] if conflict['strategic'] else [a for a in vector['strategic'] if scoped_active(a)]
    urg_rank={'unknown':0,'routine':1,'accelerated':2,'immediate':3}; str_rank={'unknown':0,'routine':1,'significant':2,'high':3}
    urgency=max((a['urgency'] for a in actions),key=urg_rank.get,default='unknown')
    strategic=max((a['significance'] for a in strategies),key=str_rank.get,default='unknown')
    public_current={'severe_observed':'localized_incident'}.get(current,current) if not POLICY['public_severe_labels_enabled'] else current
    public_outlook={'severe_threat_warning':'scoped_warning'}.get(outlook,outlook) if not POLICY['public_severe_labels_enabled'] else outlook
    # Public projection is a label limit only, not a publication authorization. Retain all factual descriptions separately.
    return {'event_id':vector['event_id'],'scope':vector['scope'],'region_id':vector['region_id'],'as_of':vector['as_of'],'policy_version':POLICY['version'],'input_digest':digest(vector),
            'preview':{'current_conditions':current,'threat_outlook':outlook},'public_label_projection':{'current_conditions':public_current,'threat_outlook':public_outlook,'authorized':False},
            'potential_severity':potential,'realized_severity':realized,'action_urgency':urgency,'strategic_significance':strategic,'preparedness_claim_ids':[a['claim_id'] for a in actions],'strategic_claim_ids':[a['claim_id'] for a in strategies],
            'reason':{'conditions':reason_current,'outlook':reason_outlook},'coverage':'complete' if 'coverage_complete' in pred else 'unknown',
            'predicate_evidence':{k:v['evidence_ids'] for k,v in pred.items()},'potential_effects':potential_effects,'realized_effects':realized_effects,
            'exposure_established':bool(exposure),'feasibility_established':bool(feasible),'media_used':False,'public_severe_gate':POLICY['public_severe_labels_enabled']}

def order_scope(results,scope):
    """Keep every distinct event, independently scoped. Recovery cannot clear other events."""
    rs=[r for r in results if r['scope']==scope]
    if len({r['event_id'] for r in rs})!=len(rs):raise ValueError('multiple revisions of same event; choose as-of first')
    c={'severe_observed':5,'localized_incident':4,'recovering':3,'no_widespread_harm_established':2,'no_new_reports':1,'unknown':0};o={'severe_threat_warning':4,'scoped_warning':3,'watch':2,'research_advisory':1,'unknown':0}
    return {'scope':scope,'events':sorted(rs,key=lambda r:(-c[r['preview']['current_conditions']],-o[r['preview']['threat_outlook']],r['event_id'])),'coverage':'unknown' if not rs or any(r['coverage']!='complete' for r in rs) else 'complete','global_weather':None}
