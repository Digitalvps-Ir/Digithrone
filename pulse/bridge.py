import urllib.parse,ipaddress
import os,sys,sqlite3,json,threading,subprocess,socket,ctypes,struct,time,statistics,concurrent.futures as cf,http.client,ssl,secrets,copy,queue
from pathlib import Path
base=Path(sys.executable if getattr(sys,"frozen",False) else __file__).resolve().parent
if not getattr(sys,"frozen",False):sys.path.insert(0,str(base))
import controller as ctl
import workspace as ws,base64
import subscriptions as feeds,defaults,advanced
import wireguard_runtime as wg
import winvpn,vault,native_import,native,uplinks
original=Path(os.environ['LOCALAPPDATA'])/'Programs'/'DigiThrone'
install=base/'engine' if (base/'engine/DigiThrone.exe').is_file() else original
loop='127.0.0.1'
lock=threading.Lock()
def emit(**event):
 with lock:
  print(json.dumps(event,ensure_ascii=True),flush=True)
def load():
 global db,settings,rows,groups,routes,source,changes,skipped
 fresh=vault.snapshot(original/'config'/'throne.db',ctl.root/'profiles-v1.dpapi')
 if fresh is None:
  fresh=sqlite3.connect(':memory:')
  defaults.create(fresh)
 fresh.row_factory=sqlite3.Row
 changes=ws.read()
 with fresh:
  skipped=feeds.apply(fresh,changes)
  source={r['id']:ws.fingerprint(r) for r in fresh.execute('select * from profiles')}
  skipped+=ws.apply(fresh,changes)
 if 'db' in globals():db.close()
 db=fresh
 settings=dict(db.execute('select key,value from settings'))
 overrides={**changes.get('resolver',{}),**changes.get('split',{}),**changes.get('expert',{})}
 settings.update(overrides)
 settings['pulse_port']=changes.get('listener',0)
 if overrides:
  with db:db.executemany('insert or replace into settings(key,value) values (?,?)',overrides.items())
 groups=dict(db.execute('select id,name from groups'))
 rows={r['id']:dict(r) for r in db.execute('select * from profiles order by id')}
 routes={r['id']:dict(r) for r in db.execute('select * from route_profiles')}
 for i,r in rows.items():
  if r['type']=='wireguard':settings['wg_'+str(i)]='false'
 settings.update({k:v for k,v in ctl.read().items() if k in ctl.switches or k in ctl.limits or k in ctl.choices or k.startswith('wg_')})
 for i,r in rows.items():
  if r['type']=='wireguard':
   settings['resolver_'+str(i)]=changes.get('wgResolvers',{}).get(str(i),wg.policy(settings,i))
def rule_count(i,r):
 if not r['is_raw']:return db.execute('select count(*) from route_rules where route_profile_id=?',(i,)).fetchone()[0]
 try:return len(json.loads(r['raw_route']).get('rules',[]))
 except (ValueError,TypeError,AttributeError):return None
def summary():
 safe='current_route_id remember_id remember_enable inbound_socks_port core_dns_in_port tun_mode_enabled system_proxy_enabled vpn_mtu vpn_strict_route enable_tun_routing random_inbound_port enable_dns_routing dns_disable_cache test_concurrent url_test_timeout_ms xray_mux_default_on mux_default_on'.split()
 safe+=list(ctl.choices)+ctl.switches+list(ctl.limits)+[k for k in settings if k.startswith("wg_")]
 return dict(wgResolvers={str(i):wg.policy(settings,i) for i,r in rows.items() if r['type']=='wireguard'},listener=settings['pulse_port'],resolver=changes.get('resolver',{}),feeds=feeds.inventory(db,changes),customRules={k:v["items"] for k,v in changes.get("rules",{}).items()},choices=ctl.choices,skipped=skipped,modified=[k for k,v in changes.get('profiles',{}).items() if v['source'] is not None],groupNames=groups,routeInfo=[dict(id=i,name=r['name'],raw=bool(r['is_raw']),rules=rule_count(i,r)) for i,r in routes.items()],blocked=ctl.blocked(),limits=ctl.limits,switches=ctl.switches,keys=sorted(k for k in settings if not k.startswith("wg_")),profiles=[dict(id=i,name=r['name'] or 'Profile '+str(i),gid=r['gid'],group=groups.get(r['gid'],''),type=r['type'],country=r['test_country'] or '') for i,r in rows.items()],settings={k:settings[k] for k in safe if k in settings},count=db.execute("select count(*) from settings").fetchone()[0],groups=len(groups),routes=len(routes))
def route():
 r=routes[int(settings['current_route_id'])]
 if not r['is_raw']:
  if rule_count(int(settings['current_route_id']),r):raise ValueError('native routing required')
  return dict(rules=[],final={-1:'proxy',-2:'direct'}[r['default_outbound_id']])
 cfg=json.loads(r['raw_route'])
 for rule in [cfg,*cfg['rules']]:
  for key in ['outbound','final']:
   if key in rule:rule[key]={'-1':'proxy','-2':'direct'}[str(rule[key])]
 for f in cfg.get('rule_set',[]):
  name=Path(f['path']).name
  if f['type']!='local' or not name.lower().endswith('.srs') or ':' in name:raise ValueError()
  target=(install/'rule-sets'/name).resolve(strict=True)
  if target.parent!=(install/'rule-sets').resolve():raise ValueError()
  f['path']=str(install/'rule-sets'/name)
 return cfg
def server(i):
 d=json.loads(rows[i]['outbound_json'])
 return d.get('server') or d.get('settings',{}).get('address') or d['peers'][0]['address']
def measure(i,n=10):
 ip=ctypes.WinDLL('iphlpapi',use_last_error=True)
 ip.IcmpCreateFile.restype=ctypes.c_void_p
 h=ctypes.c_void_p(ip.IcmpCreateFile())
 samples=[];error=None
 try:
  address=struct.unpack('<I',socket.inet_aton(socket.gethostbyname(server(i))))[0]
  reply=ctypes.create_string_buffer(256)
  for _ in range(n):
   result=ip.IcmpSendEcho(h,ctypes.c_uint32(address),b'Pulse',5,None,reply,256,1100)
   if result:
    addr,status,ms=struct.unpack_from('<III',reply)
    if status==0 and addr==address:samples.append(ms)
    elif status==11010:samples.append(None)
    else:raise OSError()
   elif ctypes.get_last_error()==11010:samples.append(None)
   else:raise OSError()
   time.sleep(.16)
 except socket.gaierror:error='DNS'
 except Exception:error='ICMP'
 finally:ip.IcmpCloseHandle(h)
 valid=[x for x in samples if x is not None]
 changes=[abs(a-b) for a,b in zip(samples,samples[1:]) if a!=None and b!=None]
 return dict(id=i,ping=round(statistics.mean(valid),1) if valid else None,jitter=round(statistics.mean(changes),1) if changes else None,loss=round(100*(n-len(valid))/n,1) if len(samples)==n else None,samples=samples,error=error)
class Session:
 def __init__(self,i):
  self.i=i;self.handshake=False;self.dns_error=False;self.children=[];self.secret=secrets.token_urlsafe(30)
 def child(self,engine,cfg):
  proc=subprocess.Popen([str(base/'PulseCore.exe')],cwd=base,stdin=-1,stdout=-1,stderr=subprocess.PIPE,creationflags=subprocess.CREATE_NO_WINDOW)
  self.children.append(proc)
  def diagnostics():
   for line in proc.stderr:
    if b'dns: lookup failed' in line.lower():self.dns_error=True
    if b'received handshake response' in line.lower():self.handshake=True
  threading.Thread(target=diagnostics,daemon=True).start()
  proc.stdin.write(json.dumps(dict(Engine=engine,Config=cfg)).encode()+b'\n');proc.stdin.flush()
  ready=queue.Queue()
  def drain():
   for line in proc.stdout:
    if line.strip()==b'READY':ready.put(line)
   ready.put(b'')
  threading.Thread(target=drain,daemon=True).start()
  if ready.get(timeout=12).strip()!=b'READY':raise RuntimeError(engine)
 def start(self,isolated=False,reuse=False,system_dns=False):
  self.attached=''
  if rows[self.i]['type']=='wireguard':
   active=wg.running()
   if active:
    if not reuse:raise RuntimeError('wireguard active')
    self.attached=wg.match(rows[self.i],active)
    if not self.attached:raise RuntimeError('adapter mismatch')
   elif reuse:raise RuntimeError('adapter gone')
  r=rows[self.i];d=json.loads(r['outbound_json']);d['tag']='proxy'
  cfg={'log':{'disabled':True},'route':({'final':'proxy','rules':[]} if isolated else route()),'outbounds':[{'type':'direct','tag':'direct'}]}
  self.port=advanced.port_check(settings.get('pulse_port',0)) or native.port(udp=True)
  self.api=native.port((self.port,))
  if self.attached:
   d=dict(type='direct',tag='proxy',bind_interface=self.attached)
   cfg['route']=dict(final='proxy',rules=[])
  elif r['type']=='xrayvless':
   x=native.port((self.port,self.api),udp=True)
   self.child('xray',{'log':{'loglevel':'none'},'inbounds':[dict(listen=loop,port=x,protocol='socks',settings=dict(udp=True))],'outbounds':[d]})
   d=dict(type='socks',tag='proxy',server=loop,server_port=x,version='5')
  elif r['type']=='wireguard':
   cfg['log']={'level':'debug'};d['system']=False
   for peer in d['peers']:peer.setdefault('allowed_ips',['0.0.0.0/0','::/0'])
   cfg['endpoints']=[d];d=None
  elif r['type'] not in ('vmess','shadowsocks'):raise ValueError()
  if d:cfg['outbounds'].insert(0,d)
  u=urllib.parse.urlsplit(settings['remote_dns'])
  if u.scheme!='https' or not u.hostname or settings['use_dns_object']=='true':raise ValueError()
  remote=dict(type='https',tag='remote',server=u.hostname,server_port=u.port or 443,path=u.path or '/dns-query',detour='proxy')
  local=dict(type='local',tag='directDNS')
  if settings['direct_dns'] not in ['localhost','local','local_dns']:
   local.update(type='udp',server=str(ipaddress.ip_address(settings['direct_dns'])))
  cfg['dns']=dict(servers=[local,remote],final='remote' if settings['dns_final_out']=='remote' else 'directDNS',disable_cache=settings['dns_disable_cache']=='true',cache_capacity=int(settings['dns_cache_capacity']),reverse_mapping=settings['dns_reverse_mapping']=='true')
  if settings.get('dns_query_timeout'):cfg['dns']['timeout']=settings['dns_query_timeout']
  if settings.get('domain_strategy'):cfg['dns']['strategy']=settings['domain_strategy']
  if settings.get('dns_disable_expire')=='true':cfg['dns']['disable_expire']=True
  if settings.get('dns_optimistic')=='true':
   t=settings.get('dns_optimistic_timeout')
   cfg['dns']['optimistic']={'enabled':True,'timeout':t} if t else True
  if r['type']=='wireguard':
   policy=wg.policy(settings,self.i)
   if isolated or policy=='doh':remote.pop('detour',None)
   cfg['dns']['final']='remote'
   if not isolated and policy not in ('doh','tunnel','windows'):
    cfg['dns']['servers'][1]=dict(type='udp',tag='remote',server=str(ipaddress.IPv4Address(policy)),detour='proxy')
   if system_dns or self.attached or (not isolated and policy=='windows'):
    cfg['dns']={'servers':[{'type':'local','tag':'directDNS'}],'final':'directDNS'}
  if isolated and len(cfg['dns']['servers'])>1:cfg['dns']['final']='remote'
  cfg['route']['default_domain_resolver']='directDNS'
  cfg['inbounds']=[dict(type='mixed',listen=loop,listen_port=self.port)]
  cfg['experimental']={'clash_api':dict(external_controller=loop+':'+str(self.api),secret=self.secret)}
  self.child('box',cfg)
 def verify(self,target='www.gstatic.com'):
  c=http.client.HTTPSConnection(loop,self.port,timeout=max(3,min(15,int(settings["url_test_timeout_ms"])/1000)),context=ssl.create_default_context())
  try:
   c.set_tunnel(target,443)
   c.request('GET','/generate_204');return c.getresponse().status==204
  except Exception:return False
  finally:c.close()
 def probe(self,host):
  c=http.client.HTTPSConnection(loop,self.port,timeout=6,context=ssl.create_default_context())
  try:
   c.set_tunnel(host,443)
   c.request('GET','/generate_204' if host=='www.gstatic.com' else '/')
   response=c.getresponse()
   response.read(256)
   return response.status
  except ssl.SSLError:return 'TLS'
  except ConnectionResetError:return 'Reset'
  except ConnectionRefusedError:return 'Refused'
  except TimeoutError:return 'Timeout'
  except Exception:return 'Failed'
  finally:c.close()
 def totals(self):
  c=http.client.HTTPConnection(loop,self.api,timeout=1)
  try:
   c.request('GET','/connections',headers={'Authorization':'Bearer '+self.secret})
   body=json.loads(c.getresponse().read());return [body['downloadTotal'],body['uploadTotal']]
  finally:c.close()
 def close(self):
  for p in reversed(self.children):
   try:p.stdin.close();p.wait(timeout=2)
   except Exception:p.kill();p.wait()
   p.stdout.close()
  self.children=[]
def main():
 load()
 vpn=winvpn.open_manager()
 emit(snapshot=summary())
 current=None;pool=cf.ThreadPoolExecutor(max(1,min(16,int(settings['test_concurrent']))));pending=set()
 def test(i):
  try:emit(result=measure(i))
  except Exception:emit(result=dict(id=i,error="ICMP",ping=None,jitter=None,loss=None))
  finally:pending.discard(i)
 try:
  for line in sys.stdin:
   a=line.strip().split(':');op=a[0]
   try:
    if op=='workspace':
     if current:emit(waitForIdle=True);continue
     if len(line)>131072:raise ValueError()
     q=json.loads(base64.b64decode(a[1],validate=True))
     if q['op'].startswith('vpn'):
      try:
       reply=vpn.handle(q,ctl.blocked)
       emit(vpn=dict(reply,tick=q['op']=='vpnStatus'))
      except Exception:emit(fault='vpn')
      finally:q.clear();line='';a=[]
      continue
     if pending:emit(waitForIdle=True);continue
     if q['op']=='importNative':
      try:
       if vpn.reserved() or ctl.blocked():emit(conflict=True);continue
       i=native_import.add(q,db,source,install)
       load();emit(snapshot=summary(),changed=i,action='importNative')
      except Exception:emit(fault='importNative')
      finally:q.clear();line='';a=[]
      continue
     if q['op']=='wgProbe':
      if vpn.reserved():emit(conflict=True);continue
      i=int(q['id'])
      if rows[i]['type']!='wireguard':raise ValueError()
      active=wg.running()
      if active:emit(wgBusy=True,reusable=bool(wg.match(rows[i],active)),id=i);continue
      candidate=Session(i)
      try:
       candidate.start(isolated=True,system_dns=q.get('systemDns') is True)
       with cf.ThreadPoolExecutor(4) as checks:
        hosts=['www.digikala.com','www.aparat.com','www.gstatic.com','www.microsoft.com']
        result=dict(zip(hosts,checks.map(candidate.probe,hosts)))
       limited=any(isinstance(v,int) and 200<=v<400 for v in result.values())
       if q.get('connect') is True and limited:
        current=candidate
        emit(active=i,port=candidate.port,isolated=True)
       emit(wgReport=result,id=i,connected=current is candidate,handshake=candidate.handshake)
      finally:
       if current is not candidate:candidate.close()
      continue
     if q['op']=='viewSplit':
      emit(splitView=uplinks.view(settings,changes.get('paths'),uplinks.inventory()));continue
     if q['op']=='pathInventory':
      nics=uplinks.inventory()
      emit(pathInventory=nics,checks=uplinks.check(nics) if q.get('test') is True else None)
      continue
     if q['op']=='viewExpert':emit(expertView=advanced.view(settings));continue
     if q['op']=='inspect':
      r=rows[int(q['id'])];o,h,p=ws.target(r['type'],json.loads(r['outbound_json']))
      emit(editor=dict(id=r['id'],host=o[h],port=o[p]))
      continue
     if q['op'] in ('addfeed','refreshfeed','resetfeed'):
      try:i=feeds.update(db,q)
      except Exception:emit(fault='feed');continue
     else:
      try:i=ws.change(db,source,q)
      except uplinks.Unavailable as err:emit(missingPath=str(err));continue
      except OSError:
       if q['op']=='listener':emit(fault='port');continue
       raise
     load();emit(snapshot=summary(),changed=i,action=q['op'])
    elif op=='check':emit(blocked=ctl.blocked())
    elif op=='test':
     for i in ([int(a[1])] if len(a)>1 else rows):
      if i in rows and i not in pending:pending.add(i);pool.submit(test,i)
    elif op=='stop':
     if current:current.close();current=None
     emit(active=None)
    elif op=='save':
     k,v=a[1:]
     if k=='test_concurrent' and pending:raise ValueError()
     ctl.save(k,v);settings[k]=v
     if k=='test_concurrent':
      pool.shutdown(wait=False);pool=cf.ThreadPoolExecutor(int(v))
     emit(saved=k,value=v)
    elif op=='start':
     if vpn.reserved():emit(conflict=True);continue
     i=int(a[1]);mode=a[2] if len(a)>2 else 'local'
     if i not in rows or mode not in ('local','native','system','tun','reuse'):raise ValueError()
     if rows[i]['type'] not in ('wireguard','shadowsocks','vmess','xrayvless') and mode=='local':emit(nativeRequired=True);continue
     if mode=='reuse' and rows[i]['type']!='wireguard':raise ValueError()
     if rows[i]['type']=='wireguard' and mode!='reuse':
      active=wg.running()
      if active:emit(wgBusy=True,reusable=bool(wg.match(rows[i],active)),id=i);continue
     if mode not in ('local','reuse') and ctl.blocked():emit(conflict=True);continue
     if current and (mode!='local' or isinstance(current,ctl.NetworkSession)):emit(conflict=True);continue
     if settings['pulse_port']:
      if current:emit(fault='fixed');continue
      try:advanced.port_check(settings['pulse_port'])
      except OSError:emit(fault='port');continue
     candidate=Session(i) if mode in ('local','reuse') else ctl.NetworkSession(i,mode,db,install,settings)
     if mode=='tun':
      nics=uplinks.inventory()
      try:candidate.bindings,chosen=uplinks.compile_paths(settings,changes.get('paths'),nics)
      except uplinks.Unavailable as err:emit(missingPath=str(err));continue
      vpnName=candidate.bindings['vpn_uplink_interface']
      if vpnName and rows[i]['type'] in ('wireguard','openvpn','ikev2','masque','masque-client'):
       emit(pathUnsupported=True);continue
      if vpnName:chosen.append(dict(app='VPN',name=vpnName,fallback=False))
      routeData=routes.get(int(settings.get('current_route_id') or 0),{})
      if chosen and routeData.get('is_raw') and routeData.get('prevent_modifications'):
       emit(pathLocked=True);continue
      candidate.chosen=chosen
      names={p['name'] for p in chosen}
      candidate.identities={(n['name'],n['id']) for n in nics if n['name'] in names}
      candidate.missing=set()
      candidate.lastCheck=time.monotonic()
     try:
      if mode=='reuse':candidate.start(reuse=True)
      else:candidate.start()
      if not Session.verify(candidate):
       if rows[i]['type']=='wireguard':
        if Session.probe(candidate,'www.microsoft.com')!=200 and not Session.verify(candidate,'connectivitycheck.gstatic.com'):raise RuntimeError('https')
       elif not Session.verify(candidate,'connectivitycheck.gstatic.com'):raise RuntimeError('https')
     except Exception:
      candidate.close();emit(failure=i,dnsError=getattr(candidate,'dns_error',False),handshake=getattr(candidate,'handshake',False));continue
     if current:current.close()
     current=candidate;emit(active=i,port=current.port,paths=getattr(current,'chosen',[]),attached=bool(getattr(current,'attached','')))
    elif op=='stats' and current:
     if isinstance(current,ctl.NetworkSession):
      if current.host.process.poll() is not None:current.close();current=None;emit(active=None)
      else:
       if getattr(current,'identities',None) and time.monotonic()-current.lastCheck>=4:
        current.lastCheck=time.monotonic()
        missing=current.identities-{(n['name'],n['id']) for n in uplinks.inventory()}
        if missing!=current.missing:
         current.missing=missing
         emit(lostPaths=sorted(name for name,_ in missing))
       emit(rates=current.rates())
     elif rows[current.i]['type']=='wireguard' and ((adapters:=wg.running()) or current.attached) and (not current.attached or wg.match(rows[current.i],adapters)!=current.attached):
      current.close();current=None;emit(active=None,detached=True)
     elif any(p.poll()!=None for p in current.children):
      current.close();current=None;emit(active=None)
     else:emit(totals=current.totals())
   except Exception:emit(fault=op)
 finally:
  if current:current.close()
  vpn.lib.vpn_shutdown()
  pool.shutdown(wait=False,cancel_futures=True)
if __name__=='__main__':
 try:main()
 except (OSError,sqlite3.Error,KeyError,ValueError):emit(offline=True)
