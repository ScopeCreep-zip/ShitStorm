"""Offline map geometry and deterministic rasterization. No web, telemetry collection or inferred severity."""
from pathlib import Path
from functools import lru_cache
import hashlib, json, re, math
from PIL import Image, ImageDraw
ROOT=Path(__file__).resolve().parents[1]

def load(p): return json.loads((ROOT/p).read_text())
def sha(p): return hashlib.sha256((ROOT/p).read_bytes()).hexdigest()
CFG=load('production/geography.json')
MAN=load(CFG['asset_manifest'])

@lru_cache(maxsize=1)
def features():
    if sha(MAN['geometry_path']) != MAN['geometry_sha256']: raise ValueError('map geometry hash mismatch')
    for a in MAN['source_files']:
        if sha(a['path'])!=a['sha256']: raise ValueError('map source hash mismatch')
    g=load(MAN['geometry_path'])
    if g['crs']!='OGC:CRS84' or len(g['features'])!=MAN['feature_count']: raise ValueError('map metadata mismatch')
    return g['features']

def find_region(region_id):
    if not re.fullmatch(r'iso3:[A-Z]{3}',region_id):return None
    matches=[f for f in features() if f['iso3']==region_id[5:]]
    return matches[0] if len(matches)==1 else None

def descriptor(region_id):
    f=find_region(region_id)
    if f is None:return None
    return {'region_id':region_id,'asset_id':MAN['asset_id'],'geometry_sha256':MAN['geometry_sha256'],'projection':CFG['projection'],'semantics':CFG['selected_region_semantics'],'credit':CFG['credit']}

def project_ring(ring,w,h):
    # The source Natural Earth polygons are split at the antimeridian. Reject any
    # unsplit jump rather than draw a false trans-world segment. Antarctica is
    # a polar polygon: retain the explicit along-pole closure.
    if len(ring)<4 or ring[0]!=ring[-1]:raise ValueError('invalid polygon ring')
    for i,(x,y) in enumerate(ring):
        if not (math.isfinite(x) and math.isfinite(y) and -180<=x<=180 and -90<=y<=90):raise ValueError('invalid coordinate')
        if i and abs(x-ring[i-1][0])>180.000001 and not (y<=-89.99 and ring[i-1][1]<=-89.99):raise ValueError('unsplit antimeridian edge')
    return [(round((x+180)/360*(w-1)),round((90-y)/180*(h-1))) for x,y in ring]

@lru_cache(maxsize=16)
def render_map(region_id,width,height,geometry_sha256):
    if geometry_sha256!=MAN['geometry_sha256']:raise ValueError('unapproved map digest')
    selected=find_region(region_id)
    if selected is None:raise ValueError('unmapped region')
    if not (32<=width<=1920 and 16<=height<=1080):raise ValueError('map dimensions')
    h=min(height,width//2);w=h*2
    tile=Image.new('RGB',(width,height),CFG['water_rgb']);geo=Image.new('RGB',(w,h),CFG['water_rgb']);d=ImageDraw.Draw(geo)
    # Subtle grid; no false inferred observations. Polygon interiors keep water.
    for lon in range(-150,180,30):
        x=round((lon+180)/360*(w-1));d.line((x,0,x,h-1),fill='#355b93')
    for lat in range(-60,90,30):
        y=round((90-lat)/180*(h-1));d.line((0,y,w-1,y),fill='#355b93')
    def draw_feature(f,highlight=False):
        for poly in f['polygons']:
            outer=project_ring(poly[0],w,h)
            if highlight:
                d.polygon(outer,fill=CFG['land_rgb']);d.line(outer,fill=CFG['selected_region_rgb'],width=3,joint='curve')
            else:d.polygon(outer,fill=CFG['land_rgb'],outline=CFG['border_rgb'])
            for hole in poly[1:]:d.polygon(project_ring(hole,w,h),fill=CFG['water_rgb'],outline=CFG['border_rgb'])
    for f in features():draw_feature(f)
    draw_feature(selected,True)
    tile.paste(geo,((width-w)//2,(height-h)//2));return tile
