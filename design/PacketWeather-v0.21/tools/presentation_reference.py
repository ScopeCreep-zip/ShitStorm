"""Offline scene, attribution and narration binding reference, not a renderer or TTS.
Every plan is TEST ONLY. No actual model, media, asset approval or network access.
"""
from reference import ROOT,load,check,canonical,digest,timestamp
from datetime import timedelta
import copy, re, math, unicodedata
from geography_reference import descriptor

LAYOUT=load('production/layouts.json'); REGION=LAYOUT['regions']; CATALOG={p['id']:p for p in load('production/products.json')['products']}
ASSETS={a['id']:a for a in load('assets/manifest.json')};NARR=load('production/narration/bindings.json'); TEMPLATES={x['id']:x for g in load('production/narration/catalog.json').values() for x in g}; LEX=load('production/narration/pronunciation.json')
FPS=30; SAMPLES=1600;RATE=48000; GUARD=NARR['cue_timing']['guard_samples']
LIFETIMES={v['id']:v['lifetime'] for v in LAYOUT['layers']};Z={v['id']:v['z'] for v in LAYOUT['layers']}
SCOPE={'consumer':'Everyday consumers','enterprise':'Enterprise environments','developer':'Software developers','critical_infrastructure':'Essential and industrial services','internet_infrastructure':'Internet infrastructure','emerging_technology':'Emerging technology'}

class InvalidPlan(ValueError): pass

def clean_text(s,max_len=1000):
    if not isinstance(s,str) or not s.strip() or len(s)>max_len:raise InvalidPlan('text length/empty')
    if any(unicodedata.category(c) in ('Cc','Cf','Cs') for c in s):raise InvalidPlan('control/bidi text')
    if any(c in s for c in '<>') or re.search(r'(?i)https?://|file:|javascript:',s):raise InvalidPlan('markup or url in display/speech text')
    return s

ONES='zero one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen'.split();TENS='zero ten twenty thirty forty fifty sixty seventy eighty ninety'.split()
def say_int(n):
    if n<20:return ONES[n]
    if n<100:return TENS[n//10]+(' '+ONES[n%10] if n%10 else '')
    if n<1000:return ONES[n//100]+' hundred'+(' '+say_int(n%100) if n%100 else '')
    for scale,label in [(10**12,'trillion'),(10**9,'billion'),(10**6,'million'),(1000,'thousand')]:
        if n>=scale:return say_int(n//scale)+' '+label+(' '+say_int(n%scale) if n%scale else '')
    raise ValueError(n)

def speak_year(n):
    return 'twenty '+say_int(n-2000) if 2010<=n<=2099 else say_int(n)

def spoken_date(value):
    t=timestamp(value);return t.strftime('%B')+' '+say_int(t.day)+', '+speak_year(t.year)

def normalize_speech(s):
    clean_text(s,2000)
    # Token-boundary replacements, longest first. CVE identifiers are indivisible and read as digits after year.
    s=re.sub(r'\bCVE-(\d{4})-(\d{4,19})\b',lambda m:'C V E, '+speak_year(int(m[1]))+', '+' '.join(ONES[int(c)] for c in m[2]),s)
    s=re.sub(r'\b(\d{4})-(\d{2})-(\d{2})\b',lambda m:spoken_date(m[0]+'T00:00:00Z'),s)
    # Only complete numeric tokens; do not corrupt versions or identifiers (unknown tokens need audition review).
    def num(m):
        raw=m[1];negative=raw.startswith('-');raw=raw.lstrip('-').replace(',','');parts=raw.split('.');value=say_int(int(parts[0]))
        if len(parts)==2:value+=' point '+' '.join(ONES[int(c)] for c in parts[1])
        return ('minus ' if negative else '')+value+(' percent' if m[2] else '')
    s=re.sub(r'(?<![\w.\-/])(-?\d{1,15}(?:,\d{3})*(?:\.\d{1,10})?)(%?)(?![\w\-/]|\.\d)',num,s)
    for token,value in sorted(LEX['overrides'].items(),key=lambda x:-len(x[0])):
        s=re.sub(r'(?<!\w)'+re.escape(token)+r'(?!\w)',lambda _:value,s)
    return s

# Draw plan records have exact local region coordinates, sorted layer order and no paths.
def node(layer,op,rect,**kwargs):
    return {'z':Z[layer],'layer':layer,'op':op,'rect':list(rect),'clip':list(rect),'lifetime':LIFETIMES[layer],**kwargs}
def text(layer,rect,value,role='body',claims=(),align='left',palette='text'):
    return node(layer,'text',rect,text=clean_text(value),role=role,align=align,palette=palette,claim_ids=list(claims))
def sprite(rect,asset_id):
    if asset_id not in ASSETS:raise InvalidPlan('unknown development asset')
    a=ASSETS[asset_id];scale=min(4,rect[2]//a['width'],rect[3]//a['height']);
    if scale<1:raise InvalidPlan('sprite cannot fit')
    w,h=a['width']*scale,a['height']*scale;x=rect[0]+(rect[2]-w)//2;y=rect[1]+(rect[3]-h)//2
    return node('symbols','sprite',[x,y,w,h],asset_id=asset_id,asset_sha256=a['sha256'],integer_scale=scale,filter='nearest')

def dedup(x):return list(dict.fromkeys(x))

def compile_slot(page,publication,start_frame,duration_frames,block_start,*,fixture_only=True):
    if not fixture_only:raise InvalidPlan('reference never authorizes production')
    check('contracts/product-page.schema.json',page);check('intelligence/publication-provenance.schema.json',publication)
    product=page['product_id'];payload=page['payload'];recipe=LAYOUT['templates'][product]['recipe'];duration_frames=int(duration_frames)
    if start_frame<0 or duration_frames<=0:raise InvalidPlan('frame range')
    local=page['publication_id'] is None
    if local and product not in ('station-id','continuity','up-next'):raise InvalidPlan('external product without publication')
    if not local:
        if (page['publication_id'],page['revision'])!=(publication['publication_id'],publication['revision']):raise InvalidPlan('publication revision mismatch')
        start_time=timestamp(block_start)+timedelta(seconds=start_frame/FPS);end_time=timestamp(block_start)+timedelta(seconds=(start_frame+duration_frames)/FPS)
        if timestamp(publication['assessment_time'])>start_time:raise InvalidPlan('future publication')
        if not page['expires_at'] or end_time>timestamp(page['expires_at']):raise InvalidPlan('page expires before end of slot')
    cm={c['claim_id']:c for c in publication['claims']}
    if len(cm)!=len(publication['claims']):raise InvalidPlan('duplicate claims')
    def claim(cid):
        if cid not in cm:raise InvalidPlan('unknown claim '+cid)
        c=cm[cid];clean_text(c['text']);
        if c['verification_status']=='disputed':raise InvalidPlan('unqualified disputed claim')
        if c['kind'] in ('external','derived'):
            if not c['evidence_ids'] or not c['credits']:raise InvalidPlan('unattributed claim')
            for cr in c['credits']:
                clean_text(cr['display_name'],100);clean_text(cr['spoken_name'],100)
                if cr['evidence_id'] not in c['evidence_ids']:raise InvalidPlan('credit not in claim lineage')
                if timestamp(cr['evidence_time'])>timestamp(publication['assessment_time']):raise InvalidPlan('future credit')
        return c
    def credits(cids):
        found={}
        for cid in cids:
            for cr in claim(cid)['credits']:
                k=(cr['source_id'],cr['evidence_time'],cr['retrospective']);found.setdefault(k,cr)
        return list(found.values())
    # Atomic reading groups: each has its own credits and claim IDs. More than two sources => defer/split with approved source pages in production, not truncate.
    def group(title,cids=(),*,meta='',asset=None,axis=None,mode='claims',chart=None,local_text=None,phase=None,map_data=None):
        cs=dedup([c for c in cids if c]);creds=credits(cs)
        if len(creds)>LAYOUT['rules']['source_credits_max']:raise InvalidPlan('credit overflow; split approved page or defer, never omit sources')
        return {'title':title,'claim_ids':cs,'credits':creds,'meta':meta,'asset':asset,'axis':axis,'mode':mode,'chart':chart,'local_text':local_text,'phase':phase,'map_data':map_data}
    def claim_groups(title,cids,meta='',asset=None):return [group(title,[c],meta=meta,asset=asset) for c in dedup([c for c in cids if c])]
    def axis_group(item,axis,title=None):
        value=item[axis];style=LAYOUT['semantic_styles'][axis][value]
        cid=item['condition_claim_id' if axis=='current_conditions' else 'outlook_claim_id']
        # Severe preview permitted only in offline fixture. Public release remains blocked.
        label=style['label'];scope=SCOPE[item['scope']]
        return group(title or ('CURRENT CONDITIONS' if axis=='current_conditions' else 'THREAT OUTLOOK'),[cid],meta=scope+' | Coverage: '+item['coverage']+' | '+item['as_of'],asset=style['development_asset_id'],axis={'name':axis,'value':value,'label':label,'semantic_asset_id':style['production_asset_id']})
    def groups(pid,p,heading=None):
        rec=LAYOUT['templates'][pid]['recipe'];title=heading or rec['title']; icon=LAYOUT['templates'][pid]['development_icon'];kind=rec['kind']
        if kind=='identity':return [group(title,local_text=clean_text(p['message']),asset=icon,mode='identity')]
        if kind=='schedule':
            nxt=p['next_product_id'];
            if nxt not in CATALOG:raise InvalidPlan('unknown next product')
            return [group(title,local_text=CATALOG[nxt]['title']+' | '+p['starts_at'],asset=icon,mode='identity')]
        if kind=='assessment':
            out=[]
            for i in p['items']:
                out.extend([axis_group(i,'current_conditions'),axis_group(i,'threat_outlook')]);out+=claim_groups('ACTION & PREPAREDNESS',i['action_claim_ids'],SCOPE[i['scope']],icon);out+=claim_groups('STRATEGIC OUTLOOK',i['strategic_claim_ids'],SCOPE[i['scope']],icon)
            return out
        if kind=='briefing':
            # Fixed 5/20/25/25/15 phases, independent of availability. The first eligible group in each phase is used; remaining items rotate next block.
            items=p['items'];i=items[0];phases=[group(title,local_text='Security on the Eights',mode='identity',asset=icon,phase='intro'),axis_group(i,'current_conditions'),group('VULNERABILITY / ADVISORY',p['advisory_claim_ids'][:1],asset=icon) if p['advisory_claim_ids'] else group('VULNERABILITY / ADVISORY',local_text='Current approved advisory unavailable.',asset='mosaic.unknown',mode='identity'),group('ACTION & PREPAREDNESS',i['action_claim_ids'][:1],asset=icon) if i['action_claim_ids'] else group('ACTION & PREPAREDNESS',local_text='No approved action is available for this briefing.',asset='mosaic.unknown',mode='identity'),group('RECAP',p['recap_claim_ids'][:1],asset=icon) if p['recap_claim_ids'] else axis_group(i,'threat_outlook')]
            for g,ph in zip(phases,['intro','current','advisory','action','recap']):g['phase']=ph
            return phases
        if kind=='table':
            out=[]
            for row in p['items']:
                if pid=='vulnerabilities':
                    # exact CVE in title context, one or more facts in separate readable detail groups; compact 3-row variant requires actual glyph-fit and source fit.
                    cids=[row[k] for k in ('name_claim_id','kev_claim_id','severity_claim_id','epss_claim_id','action_claim_id')];meta=row['cve']
                else:cids=[row[k] for k in ('product_claim_id','version_claim_id','action_claim_id','date_claim_id')];meta='APPLICABLE UPDATE GUIDANCE'
                # Preserve all facts; optional row claims can rotate independently, never merge CVSS with EPSS/conditions.
                out+=claim_groups(title,cids,meta,icon)
            return out
        if kind in ('advisory','brief'):
            c=p['title_claim_id' if kind=='advisory' else 'headline_claim_id'];rest=p['body_claim_ids']+(p.get('action_claim_ids') or []);meta=SCOPE[p['scope']] if 'scope' in p else ''
            # Approved headline is its own claim; subsequent detail pages retain the headline when credit fits, otherwise use product title with explicit scope.
            out=[group(title,[c],meta=meta,asset=icon)]
            for k in rest:
                if len(credits([c,k]))<=2:out.append(group(title,[c,k],meta=meta,asset=icon))
                else:out.append(group(title,[k],meta=meta,asset=icon))
            return out
        if kind=='router':return groups(rec['routes'][p['mode']],p['payload'],rec.get('title_override',{}).get(p['mode']))
        if kind=='map':
            geo=descriptor(p['region_id'])
            cids=[p['region_label_claim_id'],p['status_claim_id']]
            if geo is None or len(credits(cids))>1:
                return [group(title,cids,meta='Map unavailable | '+p['metric_label']+' ('+p['unit']+') | Coverage: '+p['coverage'],asset='mosaic.world',mode='map_text_fallback')]
            # This map shows geographic scope, not a severity field. No numeric
            # value becomes a color; observations and coverage remain explicit.
            return [group(title,cids,meta=p['metric_label']+' ('+p['unit']+') | Coverage: '+p['coverage'],mode='map_scope',map_data=geo)]
        if kind=='chart':
            points=p['points'];times=[timestamp(x['at']) for x in points];
            if times!=sorted(set(times)):raise InvalidPlan('chart points not strictly time ordered')
            cids=dedup([x['claim_id'] for x in points]+([p['metric_claim_id']] if pid=='media' else []))
            if not points or not any(x['value'] is not None for x in points):return [group(title,local_text='Current approved series unavailable.',asset='mosaic.unknown',mode='identity')]
            vals=[x['value'] for x in points if x['value'] is not None]
            if any(not math.isfinite(x) for x in vals):raise InvalidPlan('invalid chart value')
            unit='percent' if pid=='media' else p['unit'];
            if pid=='media' and any(x<0 or x>100 for x in vals):raise InvalidPlan('coverage percentage out of range')
            metric=p['topic'] if pid=='media' else p['metric'];lo=min(0,min(vals));hi=max(0,max(vals));
            if lo==hi:hi=lo+1
            chart={'metric':metric,'unit':unit,'start':points[0]['at'],'end':points[-1]['at'],'y_min':lo,'y_max':hi,'points':points,'missing':'gap','interpolation':'linear between consecutive non-null points only','claim_ids':cids}
            return [group(title,cids,meta='Measurement window: '+points[0]['at']+' to '+points[-1]['at'],mode='chart',chart=chart)]
        if kind=='bulletin':return claim_groups(title,[p['headline_claim_id']]+p['action_claim_ids'],SCOPE[p['scope']]+' | Valid until '+p['valid_until'],icon)
        if kind=='correction':return [group(title,[p['replacement_claim_id']],meta='Revises '+p['previous_publication_id']+' / revision '+str(p['previous_revision']),asset=icon)]
        raise InvalidPlan('unimplemented layout recipe '+kind)
    gs=groups(product,payload)
    if not gs:raise InvalidPlan('no eligible pages')
    # Keep fixed briefing phase timing; regular pages fit minimum duration, then distribute remaining frames exactly. Defer entire groups rather than truncate.
    if product=='briefing':
        durations=[x*FPS for x in LAYOUT['templates']['briefing']['recipe']['phase_seconds']]
        if sum(durations)!=duration_frames:raise InvalidPlan('briefing slot clock mismatch')
        deferred=[]
    else:
        min_secs=LAYOUT['rules']['minimum_page_exceptions'].get(product,LAYOUT['rules']['minimum_page_seconds']);capacity=max(1,duration_frames//(min_secs*FPS));deferred=gs[capacity:];gs=gs[:capacity]
        d,r=divmod(duration_frames,len(gs));durations=[d+(i<r) for i in range(len(gs))]
    pages=[];cursor=start_frame
    for n,(g,duration) in enumerate(zip(gs,durations)):
        end=cursor+duration;cid=dedup(g['claim_ids']);cr=g['credits'];cvals=[claim(x) for x in cid]
        # full-frame background, safe chrome, independent page and persistent layers
        nodes=[node('background','banded_gradient',[0,0,1920,1080],palette_from='field_top',palette_to='field_bottom',bands=LAYOUT['rules']['gradient_bands']),node('chrome','bevel',REGION['title'],palette='top'),node('chrome','bevel',REGION['body'],palette='panel'),node('chrome','rect',REGION['credits'],palette='border_dark'),node('chrome','rect',REGION['captions'],palette='border_dark'),node('chrome','rect',REGION['ticker'],palette='border_dark')]
        # Bulletin/correction switch the body palette only, keep clock, source and caption areas. Do not mask actual claims.
        exception=product in ('bulletin','correction'); body_layer='bulletin' if exception else 'content';
        if exception:nodes.append(node('bulletin','rect',REGION['body'],palette='bulletin' if product=='bulletin' else 'panel'))
        nodes.append(text('title_and_provenance',REGION['title_text'],g['title'],'headline',palette='accent'))
        if g['mode']=='chart':
            ch=g['chart'];nodes.append(node('content','chart',REGION['chart_plot'],chart=ch));nodes.append(text('content',REGION['chart_header'],ch['metric']+' ('+ch['unit']+')','secondary',cid));nodes.append(text('content',REGION['chart_legend'],g['meta']+' | Missing observations are gaps.','metadata',cid))
        elif g['mode']=='map_scope':
            nodes.append(node('content','map_scope',REGION['map_plot'],map_data=g['map_data'],claim_ids=cid))
            x,y,w,h=REGION['map_legend']
            nodes.append(text('content',[x,y,w,100],g['meta'],'metadata'))
            nodes.append(text('content',[x,y+108,w,110],cvals[0]['text'],'secondary',[cvals[0]['claim_id']]))
            nodes.append(text('content',[x,y+226,w,160],cvals[1]['text'],'body',[cvals[1]['claim_id']]))
            nodes.append(text('content',[x,y+398,w,128],'Yellow outline: scope only. Other regions unassessed.','metadata'))
        elif g['mode']=='identity':
            if g['asset']:nodes.append(sprite(REGION['icon_area'],g['asset']))
            nodes.append(text(body_layer,[570,250,1218,460],g['local_text'],'secondary',align='center'))
        else:
            if g['asset'] and not exception:nodes.append(sprite(REGION['icon_area'],g['asset']))
            # source-independent scope/date header, then classification label, then exact factual text. Each group can be split by measured text fitting.
            rect=REGION['content'] if exception else REGION['assessment_text'];x,y,w,h=rect
            if g['meta']:
                nodes.append(text(body_layer,[x,y,w,84],g['meta'],'metadata'));y+=94;h-=94
            if g['axis']:
                nodes.append(text(body_layer,[x,y,w,130],g['axis']['label'],'condition',cid,palette='accent'));y+=140;h-=140
            if not cvals:raise InvalidPlan('factual group missing approved claims')
            row_h=h//len(cvals)
            for j,c in enumerate(cvals):nodes.append(text(body_layer,[x,y+j*row_h,w,row_h-6],c['text'],'body',[c['claim_id']]))
        if cr:
            for j,c in enumerate(cr):nodes.append(text('title_and_provenance',[112,786+j*36,1690,34],c['display_name']+' | '+c['evidence_time'][:10]+(' | Retrospective' if c['retrospective'] else ''),'metadata',[i for i in cid if c['evidence_id'] in claim(i)['evidence_ids']]))
        else:nodes.append(text('title_and_provenance',[112,786,1690,34],'PACKETWEATHER | LOCAL CONTINUITY / TEST' if g['mode']=='identity' else 'PACKETWEATHER | TEST FIXTURE','metadata'))
        if g['mode']=='map_scope':
            nodes.append(text('title_and_provenance',[112,822,1690,34],g['map_data']['credit'],'metadata'))
        if any(c['kind']=='derived' for c in cvals):
            # Model attribution is distinct from sources, append to first source text only if measured fit; reference reserves an explicit label in title.
            for nn in nodes:
                if nn['layer']=='title_and_provenance' and nn['rect']==REGION['title_text']:nn['text']=g['title']+' | CICM'
        nodes.append(text('station_bug_clock',REGION['bug'],'PACKETWEATHER','ticker'))
        nodes.append(node('station_bug_clock','clock',REGION['clock'],clock_format='HH:MM UTC',role='secondary',refresh_frames=30))
        nodes.append(node('lower_display_line','crawl',REGION['ticker_text'],text='TEST ONLY • NO LIVE DATA',role='ticker',pixels_per_second=90,gap_px=96,claim_ids=[]))
        # The reserved caption layer is intentionally empty until actual audio is admitted; visual claims stay on screen.
        nodes.append(node('captions','reserved',REGION['captions']))
        intro=TEMPLATES[NARR['products'][product]['intro_template']]['text'];speech_parts=[]
        if n==0:speech_parts.append({'template_id':NARR['products'][product]['intro_template'],'caption_text':intro,'claim_ids':[],'evidence_ids':[]})
        if g['mode']=='identity' and g['local_text'] and g['local_text'] != intro:
            speech_parts.append({'template_id':'local.status','caption_text':g['local_text'],'claim_ids':[],'evidence_ids':[]})
        for c in cvals:
            sources=' and '.join(dedup([q['spoken_name']+' on '+spoken_date(q['evidence_time']) for q in c['credits']]))
            if c['kind']=='local':sentence=c['text']
            else:
                kind='derived' if c['kind']=='derived' else ('retrospective' if any(q['retrospective'] for q in c['credits']) else 'external')
                sentence=NARR['source_prefix'][kind].format(sources=sources,approved_sentence=c['text'])
            speech_parts.append({'template_id':'claim.attributed-verbatim','caption_text':sentence,'claim_ids':[c['claim_id']],'evidence_ids':c['evidence_ids']})
        if not speech_parts:speech_parts=[{'template_id':'local.status','caption_text':g['local_text'] or 'Current approved information unavailable.','claim_ids':[],'evidence_ids':[]}]
        for part in speech_parts:part['spoken_text']=normalize_speech(part['caption_text'])
        speech_text=' '.join(s['spoken_text'] for s in speech_parts);estimate=math.ceil(len(speech_text.split())/135*60*RATE+len(speech_parts)*0.6*RATE)
        motion=recipe['motion'] if n>0 or start_frame>0 else 'cut';transition=LAYOUT['motion'][motion]['frames'];window_start=(cursor+transition)*SAMPLES+GUARD;window_end=end*SAMPLES-GUARD
        fit=estimate<=min(window_end-window_start,30*RATE) and len(speech_text)<=NARR['cue_timing']['text_max_unicode']
        cue={'product_id':product,'page_index':n,'publication_id':page['publication_id'],'revision':page['revision'],'claim_ids':cid,'speech_parts':speech_parts,'template_version':NARR['version'],'pronunciation_version':LEX['version'],'allowed_start_sample':window_start,'allowed_end_sample':window_end,'estimated_samples':estimate,'estimated_fit':fit,'actual_samples':None,'approved_voice':None,'mode':'silence','reason':'unapproved_voice_and_unmeasured_audio','captions_when_admitted':'sentence-boundaries_from_actual_PCM_lengths'}
        plan={'page_index':n,'start_frame':cursor,'end_frame':end,'start_sample':cursor*SAMPLES,'end_sample':end*SAMPLES,'product_id':product,'template_id':CATALOG[product]['template'],'publication_id':page['publication_id'],'revision':page['revision'],'expires_at':page['expires_at'],'axis':g['axis'],'phase':g['phase'],'variant':g['mode'],'claim_ids':cid,'credits':cr,'evidence_ids':dedup([e for c in cvals for e in c['evidence_ids']]),'nodes':sorted(nodes,key=lambda q:q['z']),'transition':{'kind':motion,'frames':transition,'swap_at_frame':cursor+(7 if motion=='wipe' else 0)},'narration':cue,'music':{'mode':'silence','reason':'no_approved_recordings','start_sample':cursor*SAMPLES,'end_sample':end*SAMPLES,'asset_id':None},'fixture_only':True}
        plan['scene_digest']=digest(plan);pages.append(plan);cursor=end
    if cursor!=start_frame+duration_frames:raise InvalidPlan('slot drift')
    return {'fixture_only':True,'product_id':product,'start_frame':start_frame,'end_frame':cursor,'pages':pages,'deferred_claim_ids':dedup([c for g in deferred for c in g['claim_ids']]),'artwork_approved':False,'voice_approved':False,'maps_approved':False,'actual_rendered_frames':0,'actual_synthesized_samples':0}
