"""Static selection coverage only; does not certify third-party rights."""
import json
from pathlib import Path
R=Path(__file__).resolve().parents[1]
L=lambda p:json.loads((R/p).read_text())
r=L('config/rights-policy.json'); assert r['monetization'] is False
s=L('assets/selection.json')['capabilities']; assert len(s)==11 and all(x['replacement'] and x['integration'] and x['source_url'].startswith('https://') for x in s)
reg={x['id']:x for x in L('intelligence/source-registry.json')['sources']}; assert all(not x['live_enabled'] for x in reg.values())
assert all(reg[x]['replacement_source_id']=='radar' for x in ('ripe','ioda'))
a=L('intelligence/adapter-contracts.json')['contracts']['radar']; assert {x['id'] for x in a['routes']}=={'outages','http','bgp'}
assert reg['radar']['url']=='https://api.cloudflare.com'+a['routes'][0]['path']
assert 'CC-BY-NC-4.0' in L('production/music/policy.json')['allowed_licenses']
assert len(L('production/products.json')['products'])==17
assert not L('config/release-gates.json')['production_allowed']
print('11 resource capabilities have alternatives and integration notes; 3 Radar routes; 17 products preserved; noncommercial policy consistent; no live authorization.')
