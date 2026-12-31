"""Read-only inventory and opt-in per-profile network smoke test. Never log profiles."""
import json, subprocess, sys
from pathlib import Path
root=Path(__file__).parent/'out'
p=subprocess.Popen([root/'PulseBridge.exe'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True)
def receive():
 return json.loads(p.stdout.readline())
def call(cmd):
 print(cmd,file=p.stdin,flush=True)
 return receive()
try:
 snap=receive()['snapshot']
 ids=[x['id'] for x in snap['profiles']]
 print('profiles',len(ids),'groups',snap['groups'],'settings',snap['count'],'routes',snap['routes'],flush=True)
 assert ids and len(ids)==len(set(ids))
 blocked=call('check')['blocked']
 print('blocked',blocked,flush=True)
 if '--live' in sys.argv:
  print('test',file=p.stdin,flush=True)
  metrics=[receive()['result'] for _ in ids]
  assert sorted(x['id'] for x in metrics)==sorted(ids)
  print('complete samples',sum(len(x.get('samples',[]))==10 for x in metrics),flush=True)
  for n,i in enumerate(ids,1):
   res=call('start:%d:local'%i)
   print(n,'HTTPS',res.get('active')==i,'handshake',res.get('handshake','-'),flush=True)
   if 'active' in res:
    assert 'totals' in call('stats')
    assert call('stop')['active'] is None
finally:
 p.stdin.close()
 p.wait(timeout=30)
 assert not p.returncode
