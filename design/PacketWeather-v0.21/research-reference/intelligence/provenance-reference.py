"""Synthetic reference for selection mechanics only; not production publication authorization."""
def select(candidates, cutoff):
    eligible = [e for e in candidates if e['registered'] and e['rights'] and e['scope_match'] and not e['withdrawn'] and not e['superseded'] and e['time'] <= cutoff < e['expires']]
    if any(e['relation']=='opposes' for e in eligible):
        return {'status':'disputed','selected':[],'independent':0}
    support = sorted((e for e in eligible if e['relation']=='supports'), key=lambda e:(-e['authority'],-e['proximity'],-e['time'],e['id']))
    return {'status':'attributed' if support else 'abstain','selected':[e['id'] for e in support[:2]],'independent':len({e['family'] for e in support if e['family'] is not None})}

if __name__ == '__main__':
    import json
    from pathlib import Path
    fixtures=json.loads(Path(__file__).with_name('provenance-fixtures.json').read_text())
    for fixture in fixtures:
        assert select(fixture['candidates'],fixture['cutoff'])==fixture['expected'], fixture['name']
    print(f'{len(fixtures)}/{len(fixtures)} synthetic resolver fixtures passed')
