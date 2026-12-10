import json, pathlib, hashlib, string
ROOT=pathlib.Path(__file__).resolve().parent
CAT=json.loads((ROOT/'catalog.json').read_text())
INDEX={x['id']:x for group in CAT.values() for x in group}
def compile_narration(rundown):
 out=[]
 for slot in rundown['slots']:
  product=slot['product']; scene=slot['scene']; mode=scene['mode']; ids=[]
  if mode=='fallback': ids=['fallback.unavailable']
  elif product=='station-id': ids=['station-id.ident']
  elif product=='continuity': ids=['continuity.ident']
  elif product=='up-next': ids=['up-next.briefing']
  elif mode=='synthetic_assessment' and product in ('conditions','briefing'):
   fields=scene['fields']; ids=[product+'.intro']
   if fields.get('current_conditions')=='no_widespread_harm_established': ids.append('conditions.no_harm')
   if fields.get('strategic_significance')=='high': ids.append('conditions.strategic')
   # No scope/source in this fixture: do not infer them or announce migration as sourced fact.
  texts=[INDEX[i]['text'] for i in ids]
  assert all(not INDEX[i]['fields'] for i in ids)
  text=' '.join(texts); budget=slot['end_sample']-slot['start_sample']
  words=len(text.split()); estimate=int(words/135*60*48000)+48000 if text else 0
  assert estimate<=budget, (product,estimate,budget)
  out.append({'product':product,'scene_start_sample':slot['start_sample'],'scene_end_sample':slot['end_sample'],'template_ids':ids,'caption_text':text,'speech_text':text,'estimated_samples':estimate,'status':'awaiting_synthesis' if text else 'silent','text_sha256':hashlib.sha256(text.encode()).hexdigest()})
 return {'synthetic':True,'sample_rate':48000,'cues':out}
if __name__=='__main__':
 bindings=json.loads((ROOT.parent/'engine-bindings.json').read_text()); assert set(bindings)==set(CAT)-{'fallback'}
 for row in INDEX.values(): assert set(row['fields'])=={field for _,field,_,_ in string.Formatter().parse(row['text']) if field}
 rundown=json.loads((ROOT.parent/'example-rundown.json').read_text()); result=compile_narration(rundown); assert result==compile_narration(rundown)
 assert len(result['cues'])==11
 assert all('No approved fixture' not in x['speech_text'] for x in result['cues'])
 (ROOT/'example-narration.json').write_text(json.dumps(result,indent=2)+'\n')
 print(f'{len(bindings)} product families; {len(INDEX)} templates; 11 slots; estimated timing passed; deterministic repeat; fallback text verified; no audio synthesized')
