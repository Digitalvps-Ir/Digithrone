import sys,os,subprocess,sqlite3,secrets,json,time,socket
from pathlib import Path
here=Path(sys.executable if getattr(sys,"frozen",False) else __file__).resolve().parent
if not getattr(sys,'frozen',False) and (here/'out/PulseCtl.exe').is_file():
 here=here/'out'
def port(exclude=(),udp=False):
 for _ in range(32):
  try:
   with socket.socket() as s:
    s.setsockopt(socket.SOL_SOCKET,socket.SO_EXCLUSIVEADDRUSE,1)
    s.bind(('127.0.0.1',0))
    value=s.getsockname()[1]
    if value in exclude:continue
    if udp:
     with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as u:
      u.setsockopt(socket.SOL_SOCKET,socket.SO_EXCLUSIVEADDRUSE,1)
      u.bind(('127.0.0.1',value))
    return value
  except OSError:continue
 raise OSError('No free loopback port')
class Desktop:
 def __init__(self,home,fixed=0,headless=False,install=None):
  self.install=Path(install or home).resolve()
  self.headless=headless
  self.fixed=fixed
  self.home=Path(home)
  self.key=secrets.token_urlsafe(32)
  self.port=port((fixed,))
 def start(self):
  if not (here/'PulseCtl.exe').is_file():raise FileNotFoundError('PulseCtl.exe')
  with sqlite3.connect(self.home/'config'/'throne.db') as d:
   mixed=self.fixed or port((self.port,),udp=True)
   dns=port((self.port,mixed),udp=True)
   opts=dict(random_inbound_port='false',remote_api_enable='true',remote_api_key=self.key,remote_api_port=str(self.port),remote_api_lan='false',remote_api_admin_lan='false',inbound_address='127.0.0.1',inbound_socks_port=str(mixed),core_dns_in_port=str(dns),remember_enable='false',system_proxy_enabled='false',tun_mode_enabled='false',sub_auto_update='false',route_auto_update='false',start_minimal='true',enable_auto_update='false')
   d.executemany('insert or replace into settings(key,value) values (?,?)',opts.items())
  d.close()
  args=['--headless','--no-resume','--data-dir',str(self.home),'--api-listen','127.0.0.1:'+str(self.port)] if self.headless else ['-appdata',str(self.home),'-tray']
  self.process=subprocess.Popen([str(self.install/'DigiThrone.exe'),*args],cwd=self.home,stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,creationflags=subprocess.CREATE_NO_WINDOW)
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
  # The API may be listening before the asynchronous privilege probe finishes.
  # A 412 is returned before changing mode. Never retry an ambiguous PUT.
  deadline=time.monotonic()+6
  while True:
   try:return self.api('PUT','modes',dict(tun=mode=='tun',system_proxy=mode=='system'))
   except RuntimeError as error:
    if mode!='tun' or str(error)!='412:needs_privileges' or time.monotonic()>=deadline:raise
    status=self.api('GET','status')
    if status.get('capabilities',{}).get('tun') is False:raise
    if status.get('state') not in ('idle','running') or status.get('tun'):raise
    time.sleep(.25)
 def close(self):
  for m,p,b in [('PUT','modes',dict(tun=False,system_proxy=False)),('DELETE','connection',{}),('POST','shutdown',{})]:
   if self.headless and p=='modes':continue
   try:self.api(m,p,b)
   except Exception:pass
