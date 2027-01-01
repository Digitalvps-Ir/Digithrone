import socket,re,time,os,sys,sqlite3,json,tempfile,shutil,subprocess,winreg,ctypes
from pathlib import Path
from native import Desktop
import wireguard_runtime as wg
root=Path(os.environ['LOCALAPPDATA'])/'DigiThronePulseDesktop'
root.mkdir(exist_ok=True)
prefs=root/'preferences.json'
def blocked():
 try:
  if wg.running():return True
  ps=subprocess.check_output([os.path.join(os.environ['SystemRoot'],'System32','tasklist.exe'),'/fo','csv','/nh'],creationflags=subprocess.CREATE_NO_WINDOW,timeout=6).lower()
  if any(k in ps for k in (b'"digithrone.exe"',b'"digithronecore.exe"')):return True
  with winreg.OpenKey(winreg.HKEY_CURRENT_USER,r'Software\Microsoft\Windows\CurrentVersion\Internet Settings') as k:
   for item in ('ProxyEnable','AutoConfigURL'):
    try:
     if winreg.QueryValueEx(k,item)[0]:return True
    except FileNotFoundError:pass
  return False
 except Exception:return True
limits={'test_concurrent':(1,16),'url_test_timeout_ms':(2000,15000),'vpn_mtu':(1280,9000),'dns_cache_capacity':(1,1000000)}
switches='vpn_strict_route vpn_ipv6 enable_dns_routing dns_disable_cache dns_reverse_mapping dns_optimistic remote_dns_disable_ipv6 direct_dns_disable_ipv6 enable_tun_routing vpn_auto_redirect split_tunnel_dns traffic_graph_smooth enable_stats dns_use_hosts disable_private_range_bypass disable_traffic_aggregation xray_mux_default_on mux_default_on ui_animations'.split()
switches += 'mux_padding mux_brutal fragment_default_on tls_tricks_default_on quic_disable_path_mtu_discovery use_mozilla_certs dns_disable_expire dns_persist_cache dns_predefined_enable fakedns fakeip_disable_ipv6 enable_ntp xray_use_system_ca adblock_enable traffic_graph_extras'.split()
limits.update(mux_concurrency=(1,1024),mux_max_connections=(1,1024),mux_min_streams=(1,1024),xray_mux_concurrency=(1,1024),xray_mux_max_connections=(0,1024),ntp_server_port=(0,65535),traffic_graph_seconds=(10,3600))
choices={'dns_final_out':['remote','direct'],'log_level':['trace','debug','info','warn','error'],'xray_log_level':['debug','info','warning','error','none'],'mux_protocol':['smux','yamux','h2mux']}
def read():
 try:return json.loads(prefs.read_text())
 except Exception:return {}
def save(k,v):
 if k in choices:
  if v not in choices[k]:raise ValueError()
 elif k in limits:
  a,b=limits[k]
  if not v.isdigit() or not a<=int(v)<=b:raise ValueError()
 elif k in switches or (k.startswith('wg_') and k[3:].isdigit()):
  if v not in ('true','false'):raise ValueError()
 else:raise ValueError()
 obj=read();obj[k]=v
 with tempfile.NamedTemporaryFile('w',dir=root,delete=False) as f:json.dump(obj,f)
 os.replace(f.name,prefs)
def proxy_matches(port):
 try:
  with winreg.OpenKey(winreg.HKEY_CURRENT_USER,r'Software\Microsoft\Windows\CurrentVersion\Internet Settings') as k:
   if winreg.QueryValueEx(k,'ProxyEnable')[0]!=1:return False
   server=winreg.QueryValueEx(k,'ProxyServer')[0]
   return bool(re.search(r'(?:^|[=;]|://)(?:127\.0\.0\.1|localhost):'+str(port)+r'(?:$|[; ])',server,re.I))
 except OSError:return False

class NetworkSession:
 def __init__(self,i,mode,db,install,settings):
  self.i=i;self.mode=mode;self.children=[];self.db=db;self.install=install;self.settings=settings;self.host=None;self.home=None;self.bindings={}
 def start(self):
  if blocked():raise RuntimeError('conflict')
  self.home=Path(tempfile.mkdtemp(dir=root,prefix='session-'))
  for fn in ('DigiThrone.exe','DigiThroneCore.exe','wintun.dll','zeltun.dll','libcronet.dll'):
   shutil.copyfile(self.install/fn,self.home/fn)
  shutil.copytree(self.install/'rule-sets',self.home/'rule-sets')
  (self.home/'config').mkdir()
  from contextlib import closing
  with closing(sqlite3.connect(self.home/'config/throne.db')) as d, d:
   self.db.backup(d)
   vals={k:v for k,v in self.settings.items() if k in switches or k in limits or k in choices}
   if self.mode=='tun':vals.update(self.bindings)
   if d.execute("select 1 from profiles where id=? and type='wireguard'",(self.i,)).fetchone():
    vals.update(wg.native_overrides(self.settings,self.i))
   vals.update(url_scheme_auto_register='false',file_assoc_auto_register='false',core_dns_in_lan='false',windows_set_admin='false',remember_id=str(self.i))
   d.executemany('insert or replace into settings(key,value) values(?,?)',vals.items())
  if blocked():raise RuntimeError('conflict')
  self.host=Desktop(self.home,self.settings.get("pulse_port",0))
  self.host.start()
  self.host.api('PUT','connection',dict(profile=self.i))
  self.host.modes(self.mode)
  status=self.host.api('GET','status')
  if status['state']!='running' or status['tun']!=(self.mode=='tun') or status['system_proxy']!=(self.mode=='system'):raise RuntimeError('mode')
  self.port=status['inbound']['port']
  if self.host.fixed and self.host.fixed!=self.port:raise RuntimeError('port mismatch')
  deadline=time.monotonic()+6
  while time.monotonic()<deadline:
   try:
    with socket.create_connection(('127.0.0.1',self.port),timeout=.4):
     if self.mode!='system' or proxy_matches(self.port):return
   except OSError:pass
   time.sleep(.15)
  raise RuntimeError('network not ready')
 def rates(self):
  data=self.host.api('GET','stats/live')
  return [sum(data[key][d] for key in ('direct','proxy'))*8/1000000 for d in ('down','up')]
 def close(self):
  if self.host and hasattr(self.host,'process'):
   self.host.close()
   try:self.host.process.wait(timeout=10)
   except subprocess.TimeoutExpired:return
  if self.home and self.home.resolve().parent==root.resolve() and self.home.name.startswith('session-'):
   for _ in range(16):
    shutil.rmtree(self.home,ignore_errors=True)
    if not self.home.exists():break
    time.sleep(.5)
