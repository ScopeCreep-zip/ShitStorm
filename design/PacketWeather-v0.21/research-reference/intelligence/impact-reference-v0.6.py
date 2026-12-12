"""Synthetic reference classifier; no I/O beyond local fixtures. Not production."""
import json
from pathlib import Path
POLICY=json.loads(Path(__file__).with_name('impact-policy.json').read_text())
def assess(x):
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
if __name__=='__main__':
    cases=json.loads(Path(__file__).with_name('impact-fixtures.json').read_text())
    for c in cases:
        assert assess(c['input'])==c['expected'], c['id']
        for volume in (0,100,1000000):
            assert assess(dict(c['input'],media_volume=volume))==c['expected'], c['id']
    print(f'{len(cases)} synthetic fixtures and {len(cases)*3} media-invariance checks passed')
