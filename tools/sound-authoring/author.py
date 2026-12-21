"""Offline sound authoring. Never installs packages, fetches models, or contacts a TV.

JSON stdin; --staging-dir is supplied by the native app, never from a model request.
Remotif requests return inert validated recipes; Earshot requests create PCM WAVs.
"""
import argparse,hashlib,io,json,math,os,re,sys,tempfile,time,wave
from pathlib import Path

PRESETS={'tick','softtick','click','crisp','pop','blip','thud','chime','whoosh','whooshdown','shatter','none'}
RANGES={'pitch':(30,12000),'pitchEnd':(30,12000),'ms':(4,1500),'attackMs':(0,1350),'gain':(0,1),'bright':(0,1),'brightEnd':(0,1),'echo':(0,.8),'grains':(1,40)}

def number(value,low,high,name):
 if isinstance(value,bool) or not isinstance(value,(float,int)) or not math.isfinite(value) or not low<=value<=high:raise ValueError(f'{name} must be finite and between {low} and {high}.')
 return value

def recipe(value,layer=False):
 if isinstance(value,str) and value in PRESETS and not layer:return
 if not isinstance(value,dict):raise ValueError('Use a preset or a procedural recipe object.')
 allowed=set(RANGES)|{'wave','preset'}|({'layers'} if not layer else set())
 if set(value)-allowed:raise ValueError('Unsupported recipe field (files are imported through the native file picker).')
 if 'preset' in value and value['preset'] not in PRESETS:raise ValueError('Unknown sound preset.')
 if 'wave' in value and value['wave'] not in {'sine','triangle','square','noise','glass'}:raise ValueError('Unknown wave.')
 for k,(lo,hi) in RANGES.items():
  if k in value:number(value[k],lo,hi,k)
 if 'layers' in value:
  if not isinstance(value['layers'],list) or len(value['layers'])>6:raise ValueError('Use at most six layers.')
  for item in value['layers']:recipe(item,True)
 if len(json.dumps(value))>4000:raise ValueError('Recipe exceeds 4000 bytes.')

def validate(request):
 if not isinstance(request,dict):raise ValueError('Pass a sound-authoring object.')
 engine=request.get('engine')
 if engine=='remotif':
  if set(request)-{'engine','recipe'}:raise ValueError('Remotif accepts only engine and recipe.')
  recipe(request.get('recipe'));return
 if engine!='earshot':raise ValueError('engine must be remotif or earshot.')
 if set(request)-{'engine','sound','duration_ms','seed'}:raise ValueError('Earshot accepts only sound, duration_ms and seed.')
 sid=request.get('sound')
 if not isinstance(sid,str) or not (sid in {'thunder','focus','select','open'} or re.fullmatch(r'[a-z0-9_]+/[a-z0-9_-]+',sid)):raise ValueError('Use thunder, focus, select, open or a shipped procedural bank id.')
 number(request.get('duration_ms',1644 if sid=='thunder' else 200),160 if sid=='thunder' else 40,2800,'duration_ms')
 seed=request.get('seed',94)
 number(seed,0,2**32-1,'seed')
 if not isinstance(seed,int):raise ValueError('seed must be an integer.')

def build(request,staging_dir=None):
 validate(request)
 if request['engine']=='remotif':return {'kind':'recipe','engine':'remotif','recipe':request['recipe'],'models_used':False,'applied':False,'next':'Preview the recipe, then assign it through the design preview/apply/Undo workflow.'}
 if staging_dir is None:raise ValueError('Native staging directory required for rendered sound.')
 # An audit guard forbids network connections even if an optional package regresses.
 def offline(event,args):
  if event=='socket.connect':raise RuntimeError('Sound authoring is offline.')
 sys.addaudithook(offline)
 os.environ.update(EARSHOT_OFFLINE='1',HF_HUB_OFFLINE='1',TRANSFORMERS_OFFLINE='1')
 import importlib.abc
 class NoModels(importlib.abc.MetaPathFinder):
  def find_spec(self,fullname,path=None,target=None):
   if fullname.split('.')[0] in {'torch','transformers','huggingface_hub'}:raise ImportError('Model-backed modules are disabled for sound authoring.')
 blocker=NoModels();sys.meta_path.insert(0,blocker)
 try:
  try:
   import earshot,numpy as np,soxr
   from earshot.forge import bank,polish,dsp
  except ImportError as exc:raise ValueError('Configure an optional Python environment containing Earshot 0.4.0 and its procedural DSP dependencies; Remotif never installs or downloads them automatically.') from exc
  if earshot.__version__!='0.4.0':raise ValueError('This integration supports Earshot 0.4.0; choose the approved version.')
  sid=request['sound'];seed=request.get('seed',94);settings={'request':request,'seed':seed}
  start=time.perf_counter()
  if sid=='thunder':
   from earshot.forge.recipes import impact
   params=dict(dict(impact.FAMILIES_R3['impact'])['thunder'])
   duration=request.get('duration_ms',1644)/1000
   params.update(pre=0.,crack=.35,snap=.1,sheen=0.,debris=.35,blast=.5,blast_f=650.,blast_tau=.22,body=.12,body_f0=110.,body_f1=48.,sub=.08,shell=.2,roll=1.2,roll_cut=260.,roll_hold=min(.6,duration*.4),roll_fall=.36,roll_rate=2.2,roll_depth=.55,hall_wet=.18,hall_rt=.8,hall_tone=2500.,hall_damp=.65,top=6000.,gate=max(.01,duration-.12),gate_ms=min(90.,duration*200),gate_db=12.,gate_fall=min(.35,duration*.3),floor_db=-110.,width=.55)
   x=impact.render(params,dsp.rng(seed));settings.update(recipe='impact.render',base='FAMILIES_R3.impact.thunder',params=params)
  else:
   bank_id={'focus':'pro_hover_tick/soft','select':'pro_click/glass','open':'pro_pop_in/airy'}.get(sid,sid)
   entry=bank.get(bank_id)
   if entry.get('type','forge')!='forge':raise ValueError('Only shipped procedural forge entries are supported.')
   duration=request.get('duration_ms')
   x,meta=bank.render(bank_id,seed=seed,dur=None if duration is None else duration/1000,checks=False)
   settings.update(bank_id=bank_id,entry=entry,render_meta=meta)
  render_ms=(time.perf_counter()-start)*1000
  if x.ndim==2:x=x.mean(axis=1)
  if not np.all(np.isfinite(x)) or len(x)>48000*3 or np.abs(x).max()<1e-8:raise ValueError('Renderer returned nonfinite, silent or overlong audio; choose a shorter duration.')
  x=soxr.resample(x,48000,44100)
  level=polish.lufs_max(soxr.resample(x,44100,48000));gain=min(-28.-level,-3.-20*np.log10(np.abs(x).max()))
  x=x*10**(gain/20);pcm=np.rint(np.clip(x,-1,1)*32767).astype('<i2').tobytes()
  buffer=io.BytesIO()
  with wave.open(buffer,'wb') as w:w.setnchannels(1);w.setsampwidth(2);w.setframerate(44100);w.writeframes(pcm)
  data=buffer.getvalue()
  if len(data)>512*1024:raise ValueError('Rendered file exceeds 512 KiB.')
  digest=hashlib.sha256(data).hexdigest();name='earshot-'+digest[:24]+'.wav';directory=Path(staging_dir);directory.mkdir(parents=True,exist_ok=True);dest=directory/name
  fd,tmp=tempfile.mkstemp(prefix='.sound-',dir=directory)
  try:
   with os.fdopen(fd,'wb') as f:f.write(data);f.flush();os.fsync(f.fileno())
   try:os.link(tmp,dest)
   except FileExistsError:
    if dest.is_symlink() or dest.stat().st_size!=len(data) or dest.read_bytes()!=data:raise ValueError('Staging name is occupied by different content; nothing was overwritten.')
  finally:os.unlink(tmp)
  return {'kind':'file','engine':'earshot','file':name,'recipe':{'file':name,'gain':1.0},'sha256':digest,'bytes':len(data),'duration_ms':len(x)/44.1,'sr':44100,'channels':1,'bits':16,'gain_db':gain,'render_ms':render_ms,'earshot_version':earshot.__version__,'models_used':False,'applied':False,'license':'MIT; retain Earshot copyright notice with redistributed software','settings':settings,'next':'Stage on the selected device, preview, then assign through the design preview/apply/Undo workflow.'}
 finally:sys.meta_path.remove(blocker)

def main():
 parser=argparse.ArgumentParser();parser.add_argument('--staging-dir',required=True);args=parser.parse_args()
 try:
  data=sys.stdin.read(8193)
  if len(data)>8192:raise ValueError('Authoring request exceeds 8192 bytes.')
  result=build(json.loads(data),args.staging_dir);print(json.dumps(result,allow_nan=False,default=lambda x:x.item() if hasattr(x,'item') else str(x)))
 except Exception as exc:print(json.dumps({'error':str(exc)}));return 1
 return 0
if __name__=='__main__':sys.exit(main())
