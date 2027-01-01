"""Verify two simultaneous per-app TUN routes without starting a tunnel.

Run with Windows Python from pulse/ after building out/engine.
Example: python ../script/ci/e2e/windows_pulse_dual.py "Ethernet" "Wi-Fi"
Only a disposable SQLite fixture is used. No personal profiles are read.
"""
import argparse
import sqlite3
import json
import subprocess
import sys
import tempfile
from itertools import product
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "pulse"))
import defaults
import uplinks
import windows_cross_uplink as fixture

parser=argparse.ArgumentParser()
parser.add_argument("first")
parser.add_argument("second")
args=parser.parse_args()
nics=uplinks.inventory()
if args.first==args.second or not {args.first,args.second} <= {n["name"] for n in nics}:
    parser.error("Specify two distinct active Windows adapter names")
with tempfile.TemporaryDirectory() as tmp:
 root=Path(tmp)
 (root/'config').mkdir()
 d=sqlite3.connect(root/'config/throne.db')
 defaults.create(d)
 fixture.seed(d)
 for j,((left,right),mode) in enumerate(product([(args.first,args.second),(args.second,args.first)],['off','include','exclude'])):
  q=dict(mode=mode,apps='selected.exe',engine='sing-box',vpn=left,rules=[
    dict(app='Discord.exe',interface=right,backup=left),dict(app=r'C:\Games\game.exe',interface=left)])
  conf,plan=uplinks.prepare(q,nics)
  overrides,chosen=uplinks.compile_paths(conf,plan,nics)
  d.executemany('insert or replace into settings(key,value) values(?,?)',{**conf,**overrides}.items());d.commit()
  dest=root/f'dump{j}'
  dest.mkdir()
  exe=Path('out/engine/DigiThrone.exe').resolve()
  subprocess.run([exe,'-dump-configs',dest,'-appdata',root],timeout=25,capture_output=True,check=True)
  files=list(dest.glob('profile-*.tun.json'))
  assert len(files)==2,len(files)
  for f in files:
   doc=json.loads(f.read_text(encoding='utf-8-sig'))
   assert not doc.get('error'),doc.get('error')
   cfg=doc['singbox']
   bound={o['tag']:o.get('bind_interface') for o in cfg['outbounds']}
   assert [rule['name'] for rule in chosen]==[right,left]
   for k,rule in enumerate(chosen):
    name='process_name' if k==0 else 'process_path'
    matches=[r for r in cfg['route']['rules'] if rule['app'] in r.get(name,[])]
    assert len(matches)==1 and bound[matches[0]['outbound']]==rule['name'],matches
   assert cfg['route']['find_process']
   rules=cfg['route']['rules']
   selected=[i for i,r in enumerate(rules) if 'selected.exe' in r.get('process_name',[])]
   if mode=='off':
    assert not selected
   else:
    assert len(selected)==1
    idx=selected[0]
    assert rules[idx]['outbound']==('proxy' if mode=='include' else 'direct')
    assert all(any(row['app'] in r.get('process_name',[])+r.get('process_path',[]) for r in rules[:idx]) for row in chosen)
    if mode=='include':assert rules[idx+1].get('outbound')=='direct'
   print('PASS',f.name,left,right,mode,'two simultaneous routes and process discovery')
 d.close()