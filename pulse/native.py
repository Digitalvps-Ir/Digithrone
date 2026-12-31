import sys,os,subprocess,sqlite3,secrets,json,time,socket
from pathlib import Path
here=Path(sys.executable if getattr(sys,"frozen",False) else __file__).resolve().parent
def port():
 with socket.socket() as s:
  s.bind(('127.0.0.1',0))
  return s.getsockname()[1]
class Desktop:
 def __init__(self,home,fixed=0):
  self.fixed=fixed
  self.home=Path(home)
  self.key=secrets.token_urlsafe(32)
  self.port=port()
  while self.port==fixed:self.port=port()
 def start(self):
  with sqlite3.connect(self.home/'config'/'throne.db') as d:
   mixed=self.fixed or port()
   while mixed==self.port:mixed=port()
   dns=port()
   while dns in (mixed,self.port):dns=port()
   opts=dict(random_inbound_port='false',remote_api_enable='true',remote_api_key=self.key,remote_api_port=str(self.port),remote_api_lan='false',remote_api_admin_lan='false',inbound_address='127.0.0.1',inbound_socks_port=str(mixed),core_dns_in_port=str(dns),remember_enable='false',system_proxy_enabled='false',tun_mode_enabled='false',sub_auto_update='false',route_auto_update='false',start_minimal='true',kill_switch='false',enable_auto_update='false')
   d.executemany('insert or replace into settings(key,value) values (?,?)',opts.items())
  d.close()
  self.process=subprocess.Popen([str(self.home/'DigiThrone.exe'),'-appdata',str(self.home),'-tray'],cwd=self.home,stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
  for n in range(60):
   if self.process.poll()!=None:raise RuntimeError('exit')
   try:return self.api('GET','status')
   except Exception:time.sleep(.6)
  raise TimeoutError()
 def api(self,method,path,body=None):
  obj=dict(method=method,path='/v1/'+path)
  if body!=None:obj['body']=body
  res=subprocess.run([str(here/'PulseCtl.exe')],input=json.dumps(dict(Request=obj,Key=self.key,Port=self.port)).encode(),capture_output=True,timeout=50,creationflags=subprocess.CREATE_NO_WINDOW,check=True)
  result=json.loads(res.stdout)
  if result['status']>=400:raise RuntimeError(str(result['status'])+':'+str(result.get('error',{}).get('code','error')))
  return result['body']
 def modes(self,mode):
  return self.api('PUT','modes',dict(tun=mode=='tun',system_proxy=mode=='system'))
 def close(self):
  for m,p,b in [('PUT','modes',dict(tun=False,system_proxy=False)),('DELETE','connection',{}),('POST','shutdown',{})]:
   try:self.api(m,p,b)
   except Exception:pass
