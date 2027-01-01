import socket,re,time,os,sys,sqlite3,json,tempfile,shutil,subprocess,winreg,ctypes
from pathlib import Path
from native import Desktop
import wireguard_runtime as wg
root=Path(os.environ['LOCALAPPDATA'])/'DigiThronePulseDesktop'
root.mkdir(exist_ok=True)
prefs=root/'preferences.json'
store=None
def reclaim_sessions():
 # Only directories created by this version, with no live controller or child.
 import stat
 try:
  tasks=subprocess.check_output([os.path.join(os.environ['SystemRoot'],'System32','tasklist.exe'),'/fo','csv','/nh'],creationflags=subprocess.CREATE_NO_WINDOW,timeout=6).lower()
  if any(k in tasks for k in (b'"digithrone.exe"',b'"digithronecore.exe"')):return
 except Exception:return
 for home in root.glob('session-*'):
  try:
   if home.resolve().parent!=root.resolve() or home.lstat().st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT:continue
   marker=home/'owner.json'
   if time.time()-marker.stat().st_mtime<300 or marker.stat().st_size>128:continue
   info=json.loads(marker.read_text(encoding='ascii'))
   if info.get('version')!=1 or type(info.get('pid'))!=int or info['pid']<1:continue
   if ('"'+str(info['pid'])+'"').encode() in tasks:continue
   if any(p.lstat().st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT for p in home.rglob('*')):continue
   shutil.rmtree(home)
  except (OSError,ValueError,AttributeError):continue

def blocked(allow_wireguard=False):
 try:
  if not allow_wireguard and wg.running():return True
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
 if store is not None:return store.data()["preferences"]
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
 if store is not None:return store.set_prefs(obj)
 with tempfile.NamedTemporaryFile('w',dir=root,delete=False) as f:json.dump(obj,f)
 os.replace(f.name,prefs)
def proxy_matches(port):
 try:
  with winreg.OpenKey(winreg.HKEY_CURRENT_USER,r'Software\Microsoft\Windows\CurrentVersion\Internet Settings') as k:
   if winreg.QueryValueEx(k,'ProxyEnable')[0]!=1:return False
   server=winreg.QueryValueEx(k,'ProxyServer')[0]
   return bool(re.search(r'(?:^|[=;]|://)(?:127\.0\.0\.1|localhost):'+str(port)+r'(?:$|[; ])',server,re.I))
 except OSError:return False

def prepare_dns_rules(db):
 # In the bundled native generator a leading raw sniff suppresses the
 # early sniff, but the raw list itself executes *after* DNS and split rules.
 # Remove only the redundant plain marker in this disposable database.
 for rid,raw in db.execute('select id,raw_route from route_profiles where is_raw=1 and prevent_modifications=0').fetchall():
  try:route=json.loads(raw)
  except (TypeError,ValueError):continue
  rules=route.get('rules') if isinstance(route,dict) else None
  if not isinstance(rules,list) or not rules or rules[0]!={'action':'sniff'}:continue
  if any(isinstance(r,dict) and r.get('action')=='hijack-dns' for r in rules):continue
  route['rules']=rules[1:]
  db.execute('update route_profiles set raw_route=? where id=?',(json.dumps(route),rid))

class NetworkSession:
 def __init__(self,i,mode,db,install,settings):
  self.i=i;self.mode=mode;self.children=[];self.db=db;self.install=install;self.settings=settings;self.host=None;self.home=None;self.bindings={}
 def conflict(self):
  local=self.mode=='local' and self.db.execute('select type from profiles where id=?',(self.i,)).fetchone()[0]!='wireguard'
  return blocked(allow_wireguard=local)
 def start(self):
  if self.conflict():raise RuntimeError('conflict')
  self.home=Path(tempfile.mkdtemp(dir=root,prefix='session-'))
  (self.home/'owner.json').write_text(json.dumps({'version':1,'pid':os.getpid()}),encoding='ascii')
  # Keep one installed engine identity for elevation and firewall rules.
  # Only runtime data belongs in the session directory.
  (self.home/'config').mkdir()
  from contextlib import closing
  with closing(sqlite3.connect(self.home/'config/throne.db')) as d, d:
   self.db.backup(d)
   prepare_dns_rules(d)
   vals={k:v for k,v in self.settings.items() if k in switches or k in limits or k in choices}
   if self.mode=='tun':vals.update(self.bindings)
   if self.settings.get('pulse_family','auto')!='manual':
    import uplinks
    try:nics=uplinks.inventory()
    except OSError:nics=[]
    profile=d.execute('select type from profiles where id=?',(self.i,)).fetchone()[0]
    vals.update(uplinks.family_overrides(self.settings,nics,self.mode,profile,self.bindings))
   # Convert every WireGuard profile, including secondary route outbounds.
   # Never fall through to the legacy serializer, which widens AllowedIPs.
   for pid,raw in d.execute("select id,outbound_json from profiles where type='wireguard'").fetchall():
    doc=json.loads(raw)
    binding=self.bindings.get('vpn_uplink_interface','') if pid==self.i else ''
    if doc.get('digithrone_gateway'):
     import uplinks
     doc=wg.select_peer(doc,uplinks.inventory(),binding)
    if pid==self.i:
     if self.mode=='tun' and not binding:
      import uplinks
      binding=wg.physical_binding(doc,uplinks.inventory())
     vals.update(wg.prepare(doc,self.settings,pid,binding))
     if self.mode=='tun' and wg.shared_dns(doc,self.settings):
      vals['split_tunnel_dns']='false'
     self.health=wg.Health(self.home/'config',doc)
     # The endpoint owns this binding. Avoid the native outbound-only bind step.
     if binding:vals['vpn_uplink_interface']=''
    try:outbound=wg.endpoint(doc,binding)
    except wg.ProfileError:
     if pid==self.i:raise
     outbound=dict(type='custom',subtype='outbound',config=json.dumps(dict(type='block')))
    d.execute("update profiles set type='custom',outbound_json=? where id=?",(json.dumps(outbound),pid))
   vals.update(url_scheme_auto_register='false',file_assoc_auto_register='false',core_dns_in_lan='false',windows_set_admin='false',remember_id=str(self.i))
   d.executemany('insert or replace into settings(key,value) values(?,?)',vals.items())
  if self.conflict():raise RuntimeError('conflict')
  if self.mode=='tun' and getattr(self,'path_rows',None):
   from path_control import Channel
   self.channel=Channel(self.path_rows)
   self.channel.open(self.home/'config',vals.get('direct_dns_disable_ipv6',self.settings.get('direct_dns_disable_ipv6'))=='true')
  self.host=Desktop(self.home,self.settings.get("pulse_port",0),headless=self.mode in ('local','native'),install=self.install)
  self.host.start()
  # A WireGuard session must never contact its peer in Local before TUN.
  # Otherwise the first engine's success can mask failure after the mode reload.
  before=self.mode=='tun' and getattr(self,'health',None) is not None
  if before:self.host.modes('tun')
  self.host.api('PUT','connection',dict(profile=self.i))
  if not before and self.mode in ('tun','system'):self.host.modes(self.mode)
  if getattr(self,'channel',None):self.channel.attach(self.chosen[:len(self.path_rows)])
  status=self.host.api('GET','status')
  if status['state']!='running' or status['tun']!=(self.mode=='tun') or status['system_proxy']!=(self.mode=='system'):raise RuntimeError('mode')
  if self.settings.get('kill_switch')=='true' and status.get('kill_switch')!='armed':raise RuntimeError('protection not armed')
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
 def check_mode(self):
  status=self.host.api('GET','status')
  if (status['state']!='running' or status['tun']!=(self.mode=='tun') or
      status['system_proxy']!=(self.mode=='system') or status['inbound']['port']!=self.port):return False
  if self.settings.get('kill_switch')=='true' and status.get('kill_switch')!='armed':return False
  if self.mode=='system' and not proxy_matches(self.port):return False
  try:
   with socket.create_connection(('127.0.0.1',self.port),timeout=.5):return True
  except OSError:return False
 def rates(self):
  data=self.host.api('GET','stats/live')
  return [sum(data[key][d] for key in ('direct','proxy'))*8/1000000 for d in ('down','up')]
 def close(self):
  if getattr(self,'health',None):self.health.close()
  if getattr(self,'channel',None):self.channel.close()
  if self.host and hasattr(self.host,'process'):
   self.host.close()
   try:self.host.process.wait(timeout=10)
   except subprocess.TimeoutExpired:return
  if self.home and self.home.resolve().parent==root.resolve() and self.home.name.startswith('session-'):
   for _ in range(16):
    shutil.rmtree(self.home,ignore_errors=True)
    if not self.home.exists():break
    time.sleep(.5)
