import os,sys,sqlite3,json,threading,socket,ctypes,struct,time,statistics,concurrent.futures as cf,http.client,ssl
from pathlib import Path
base=Path(sys.executable if getattr(sys,"frozen",False) else __file__).resolve().parent
if not getattr(sys,"frozen",False):sys.path.insert(0,str(base))
import controller as ctl
import workspace as ws,base64
import subscriptions as feeds,advanced
import wireguard_runtime as wg
import winvpn,unified,native_import,uplinks
original=Path(os.environ['LOCALAPPDATA'])/'Programs'/'DigiThrone'
install=(base if getattr(sys,'frozen',False) else base/'out')/'engine'
loop='127.0.0.1'
lock=threading.Lock()
def emit(**event):
 with lock:
  print(json.dumps(event,ensure_ascii=True),flush=True)
def load():
 global db,settings,rows,groups,routes,source,changes,skipped
 if ctl.store is None:ctl.store=unified.Store(original/'config'/'throne.db')
 changes=ws.read()
 fresh,source=ctl.store.working(changes,ctl.read())
 skipped=0
 if 'db' in globals():db.close()
 db=fresh
 settings=dict(db.execute('select key,value from settings'))
 settings['pulse_port']=changes.get('listener',0)
 settings['pulse_family']=changes.get('family','auto')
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
 return dict(hasRestore=unified.path().with_suffix('.restore').is_file(),wgResolvers={str(i):wg.policy(settings,i) for i,r in rows.items() if r['type']=='wireguard'},listener=settings['pulse_port'],resolver=changes.get('resolver',{}),feeds=feeds.inventory(db,changes),customRules={k:v["items"] for k,v in changes.get("rules",{}).items()},choices=ctl.choices,skipped=skipped,modified=[k for k,v in changes.get('profiles',{}).items() if v['source'] is not None],groupNames=groups,routeInfo=[dict(id=i,name=r['name'],raw=bool(r['is_raw']),rules=rule_count(i,r)) for i,r in routes.items()],blocked=ctl.blocked(),limits=ctl.limits,switches=ctl.switches,keys=sorted(k for k in settings if not k.startswith("wg_")),profiles=[dict(id=i,name=r['name'] or 'Profile '+str(i),gid=r['gid'],group=groups.get(r['gid'],''),type=r['type'],country=r['test_country'] or '') for i,r in rows.items()],settings={k:settings[k] for k in safe if k in settings},count=db.execute("select count(*) from settings").fetchone()[0],groups=len(groups),routes=len(routes))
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
class Session(ctl.NetworkSession):
 def __init__(self,i,mode='local'):
  self.i=i;self.mode=mode;self.handshake=None;self.dns_error=False;self.home=None;self.host=None;self.attached='';self.bindings={}
 def start(self,isolated=False,reuse=False,system_dns=False):
  if rows[self.i]['type']=='wireguard':
   active=wg.running()
   if active:
    if not reuse:raise RuntimeError('wireguard active')
    self.attached=wg.match(rows[self.i],active)
    if not self.attached:raise RuntimeError('adapter mismatch')
   elif reuse:raise RuntimeError('adapter gone')
  self.db=db;self.settings=settings;self.install=install
  self.isolated=isolated;self.system_dns=system_dns
  super().start()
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
def start_verified(candidate):
 if candidate.mode=='reuse':candidate.start(reuse=True)
 else:candidate.start()
 if Session.verify(candidate):return
 if rows[candidate.i]['type']=='wireguard' and Session.probe(candidate,'www.microsoft.com')==200:return
 if not Session.verify(candidate,'connectivitycheck.gstatic.com'):raise RuntimeError('https')


def bind_paths(candidate,nics,bindings,chosen,cooldown=0):
 candidate.bindings=bindings
 candidate.chosen=list(chosen)
 vpn_name=bindings['vpn_uplink_interface']
 if vpn_name:candidate.chosen.append(dict(app='VPN',name=vpn_name,fallback=False))
 candidate.monitor=uplinks.PathMonitor(settings,changes.get('paths'),bindings,nics,time.monotonic(),cooldown)


def rebind(current,target,vpn):
 # Recheck the complete assignment before stopping, then again before starting.
 plan=changes.get('paths')
 def permitted():
  return (current.mode=='tun' and current.monitor.enabled and settings.get('kill_switch')!='true'
          and not vpn.reserved() and not wg.running())
 if not permitted():return current
 nics=uplinks.inventory()
 try:
  if uplinks.compile_paths(settings,plan,nics)[0]!=target:return current
 except uplinks.Unavailable:return current
 if not current.check_mode():return current
 emit(switching=True)
 try:
  current.close()
  if current.host.process.poll() is None:
   current.monitor.enabled=False
   emit(switchIncomplete=True)
   return current
  for rollback in (False,True):
   if not permitted() or ctl.blocked():break
   nics=uplinks.inventory()
   if rollback:
    if not current.monitor.identities.issubset({(n['name'],n['id']) for n in nics}):break
    bindings=current.bindings
    chosen=[p for p in current.chosen if p['app']!='VPN']
   else:
    try:bindings,chosen=uplinks.compile_paths(settings,plan,nics)
    except uplinks.Unavailable:continue
    if bindings!=target:continue
   candidate=Session(current.i,'tun')
   bind_paths(candidate,nics,bindings,chosen,60)
   try:
    start_verified(candidate)
   except Exception:
    candidate.close()
    if candidate.host and getattr(candidate.host,'process',None) and candidate.host.process.poll() is None:break
    continue
   candidate.monitor.until=time.monotonic()+60
   emit(active=candidate.i,port=candidate.port,paths=candidate.chosen,rebound=True,rollback=rollback)
   return candidate
 except Exception:
  pass
 emit(active=None,switchFailed=True)
 return None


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
     if q['op'] in ('checkpoint','restorePoint'):
      if vpn.reserved():emit(conflict=True);continue
      if q['op']=='checkpoint':ctl.store.checkpoint()
      elif q.get('confirmed') is True:
       ctl.store.restore()
       load()
       pool.shutdown(wait=False)
       pool=cf.ThreadPoolExecutor(max(1,min(16,int(settings['test_concurrent']))))
      else:raise ValueError()
      emit(snapshot=summary(),action=q['op'],changed=0)
      continue
     if q['op']=='importNative':
      try:
       if vpn.reserved() or ctl.blocked():emit(conflict=True);continue
       i=native_import.add(q,db,source,install)
       load();emit(snapshot=summary(),changed=i,action='importNative')
      except Exception:emit(fault='importNative')
      finally:q.clear();line='';a=[]
      continue
     if q['op']=='wgProbe':
      if settings.get('kill_switch')=='true':emit(protectionRequired=True);continue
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
      except (RuntimeError,TimeoutError,OSError):
       emit(probeFailed=True)
      finally:
       if current is not candidate:candidate.close()
      continue
     if q['op']=='viewSplit':
      emit(splitView=uplinks.view(settings,changes.get('paths'),uplinks.inventory()));continue
     if q['op']=='pathInventory':
      nics=uplinks.inventory()
      emit(pathInventory=nics,checks=uplinks.check(nics) if q.get('test') is True else None)
      continue
     if q['op']=='viewExpert':
      try:families=sorted({r['family'] for nic in uplinks.inventory() for r in nic['routes']})
      except OSError:families=[]
      emit(expertView=dict(advanced.view(settings),family=settings['pulse_family'],families=families));continue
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
     if mode=='reuse' and rows[i]['type']!='wireguard':raise ValueError()
     if settings.get('kill_switch')=='true' and mode!='tun':emit(protectionRequired=True);continue
     if rows[i]['type']=='wireguard' and mode!='reuse':
      active=wg.running()
      if active:emit(wgBusy=True,reusable=bool(wg.match(rows[i],active)),id=i);continue
     if current or ctl.blocked(allow_wireguard=mode=='reuse'):emit(conflict=True);continue
     if settings['pulse_port']:
      if current:emit(fault='fixed');continue
      try:advanced.port_check(settings['pulse_port'])
      except OSError:emit(fault='port');continue
     candidate=Session(i,mode)
     if mode=='tun':
      nics=uplinks.inventory()
      try:candidate.bindings,chosen=uplinks.compile_paths(settings,changes.get('paths'),nics)
      except uplinks.Unavailable as err:emit(missingPath=str(err));continue
      except uplinks.PathConflict:emit(pathConflict=True);continue
      vpnName=candidate.bindings['vpn_uplink_interface']
      if vpnName and rows[i]['type'] in ('wireguard','openvpn','ikev2','masque','masque-client'):
       emit(pathUnsupported=True);continue
      groupRoute=db.execute('select route_id from groups where id=?',(rows[i]['gid'],)).fetchone()
      routeId=groupRoute[0] if groupRoute and (groupRoute[0] or 0)>0 else int(settings.get('current_route_id') or 0)
      routeData=routes.get(routeId,{})
      if routeData.get('is_raw') and routeData.get('prevent_modifications') and uplinks.requires_editable_route(settings,candidate.bindings,chosen):
       emit(pathLocked=True);continue
      bind_paths(candidate,nics,candidate.bindings,chosen)
     try:
      start_verified(candidate)
     except Exception:
      candidate.close();emit(failure=i,dnsError=getattr(candidate,'dns_error',False),handshake=getattr(candidate,'handshake',False));continue
     if current:current.close()
     current=candidate;emit(active=i,port=current.port,paths=getattr(current,'chosen',[]),attached=bool(getattr(current,'attached','')))
    elif op=='suspend':
     if not current:vpn.suspend()
    elif op=='resume':
     if current:
      current.lastHealth=-100
      monitor=getattr(current,'monitor',None)
      if monitor:monitor.target=None;monitor.last=-100
      emit(unhealthy=not current.check_mode())
     else:emit(vpn=dict(vpn.resume(ctl.blocked),tick=True))
    elif op=='stats' and current:
     if rows[current.i]['type']=='wireguard' and ((adapters:=wg.running()) or current.attached) and (not current.attached or wg.match(rows[current.i],adapters)!=current.attached):
      current.close();current=None;emit(active=None,detached=True)
     else:
      if current.host.process.poll() is not None:current.close();current=None;emit(active=None)
      else:
       now=time.monotonic()
       monitor=getattr(current,'monitor',None)
       if monitor and monitor.identities and now-monitor.last>=4:
        previous=monitor.missing
        target=monitor.sample(uplinks.inventory(),now)
        if monitor.missing!=previous:emit(lostPaths=sorted(name for name,_ in monitor.missing))
        if target:
         current=rebind(current,target,vpn)
         if not current:continue
       if now-getattr(current,'lastHealth',0)>=12:
        current.lastHealth=now
        if not current.check_mode():
         emit(unhealthy=True)
         current.lastHealth=now-8
         continue
        emit(unhealthy=False)
       emit(rates=current.rates())
   except Exception:emit(fault='stats' if op=='resume' else op)
 finally:
  if current:current.close()
  vpn.lib.vpn_shutdown()
  db.close()
  ctl.store.close()
  pool.shutdown(wait=False,cancel_futures=True)
if __name__=='__main__':
 try:main()
 except unified.MigrationConflict:emit(migrationConflict=True,offline=True)
 except (OSError,sqlite3.Error,KeyError,ValueError):emit(offline=True)
