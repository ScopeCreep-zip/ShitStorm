"""Synthetic reference classifier; no I/O beyond local fixtures. Not production."""
import json
from pathlib import Path
POLICY=json.loads(Path(__file__).with_name('impact-policy.json').read_text())
def legacy_assess(x):
    m,r=x.get('potential_magnitude'),x.get('potential_reach')
    essential=x.get('potential_essential',False)
    potential=('unknown' if m is None or r is None else 'minimal' if m=='negligible' else 'severe' if m=='severe' and (r>=POLICY['severe_reach_min'] or essential) else 'moderate' if m in ('material','severe') else 'limited')
    a=x['realization']; e=x['current_evidence']
    if e!='sufficient' or a=='unknown': state='unknown'
    elif a=='none': state='no_new_reports' if x.get('coverage_current',False) else 'unknown'
    elif a=='observed_harm':
        om,orr=x.get('observed_magnitude'),x.get('observed_reach')
        if om is None or orr is None: state='unknown'
        else: state='severe_observed' if ((om in ('material','severe') and orr>=POLICY['severe_reach_min'] and x.get('observed_exposure') in POLICY['broad_exposure']) or (om=='severe' and x.get('observed_essential',False))) else 'localized_incident'
    elif a=='confirmed_exploitation': state='severe_threat_warning' if potential=='severe' and (essential or x.get('potential_exposure') in POLICY['warning_exposure']) else 'scoped_warning'
    elif a=='indicators': state='watch'
    elif a=='research': state='research_advisory'
    else: raise ValueError('unsupported realization')
    return {'potential':potential,'condition':state}
def assess(x):
    """Draft decision logic on already qualified inputs; not an evidence extractor."""
    old = legacy_assess(x)
    a = x['realization']
    current = old['condition']
    # Warnings describe threats, not realized consequences.
    if current in ('research_advisory','watch','scoped_warning','severe_threat_warning'):
        current = 'no_widespread_harm_established' if x.get('coverage_current') else 'unknown'
    outlook = old['condition'] if old['condition'] in ('research_advisory','watch','scoped_warning','severe_threat_warning') else 'unknown'
    if x.get('hazard_evidence') == 'sufficient' and x.get('credible_emerging_hazard') is True and outlook in ('unknown','research_advisory'):
        outlook = 'watch'
    if x.get('observed_impact_evidence') == 'sufficient' and a == 'observed_harm':
        if x.get('severe_human_harm') is True or x.get('severe_physical_harm') is True or x.get('severe_functional_harm') is True:
            current = 'severe_observed'
    urgency = x.get('preparedness_action','unknown') if x.get('action_evidence') == 'sufficient' else 'unknown'
    strategic = x.get('strategic_significance','unknown') if x.get('strategic_evidence') == 'sufficient' else 'unknown'
    return {'potential':old['potential'],'current_conditions':current,'threat_outlook':outlook,'action_urgency':urgency,'strategic_significance':strategic}

if __name__=='__main__':
    legacy = json.loads(Path(__file__).with_name('impact-fixtures.json').read_text())
    for c in legacy:
        assert legacy_assess(c['input']) == c['expected'], c['id']
    cases = json.loads(Path(__file__).with_name('impact-fixtures-v0.7.json').read_text())
    for c in cases:
        assert assess(c['input']) == c['expected'], (c['id'],assess(c['input']))
        for volume in (0,100,1000000):
            assert assess(dict(c['input'],media_volume=volume)) == c['expected'], c['id']
    print(f'{len(legacy)} legacy fixtures, {len(cases)} revised fixtures, {len(cases)*3} media-invariance checks passed')
