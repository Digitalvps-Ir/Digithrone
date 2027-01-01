"""Resolve host-only network choices just before starting a Windows TUN."""
import concurrent.futures, ctypes as C, http.client, ipaddress, json, ntpath
import socket, ssl, sys, time
import advanced


class Unavailable(ValueError):
    pass


# Prefixes of the Windows IP Helper structures through FirstGatewayAddress.
class Address(C.Structure):
    pass
Address._fields_=[('header',C.c_uint64),('next',C.POINTER(Address)),
                  ('addr',C.c_void_p),('length',C.c_int)]
class Adapter(C.Structure):
    pass
U=C.c_uint32
Adapter._fields_=[('length',U),('index',U),('next',C.POINTER(Adapter)),
    ('uid',C.c_char_p),('addresses',C.POINTER(Address)),('unused',C.c_void_p*5),
    ('name',C.c_wchar_p),('mac',C.c_ubyte*8),('maclen',U),('flags',U),
    ('mtu',U),('kind',U),('oper',U),('index6',U),('zones',U*16),
    ('prefix',C.c_void_p),('tx',C.c_uint64),('rx',C.c_uint64),
    ('wins',C.c_void_p),('gateways',C.POINTER(Address))]


def addresses(ptr,gateway=False):
    result={}
    while ptr:
        entry=ptr.contents
        ptr=entry.next
        if not entry.addr or entry.length<16:continue
        family=C.c_ushort.from_address(entry.addr).value
        if family==socket.AF_INET:raw=C.string_at(entry.addr+4,4)
        elif family==socket.AF_INET6 and entry.length>=28:raw=C.string_at(entry.addr+8,16)
        else:continue
        a=ipaddress.ip_address(raw)
        if a.is_unspecified or a.is_loopback or a.is_multicast or str(a)=='255.255.255.255':continue
        if a.is_link_local and not (gateway and a.version==6):continue
        result.setdefault(a.version,str(a))
    return result


def inventory():
    size=U(16384)
    for _ in range(3):
        buf=C.create_string_buffer(size.value)
        code=C.windll.iphlpapi.GetAdaptersAddresses(socket.AF_UNSPEC,0x8e,None,buf,C.byref(size))
        if code!=111:break
    if code:raise OSError(code,'adapter inventory')
    cur=C.cast(buf,C.POINTER(Adapter))
    result=[]
    while cur:
        nic=cur.contents
        cur=nic.next
        if nic.kind not in (6,71) or nic.oper!=1 or not nic.name or not nic.uid:continue
        ips=addresses(nic.addresses)
        gateways=addresses(nic.gateways,True)
        routes=[dict(family=v,ip=ips[v],gateway=gateways[v],index=index)
                for v,index in ((4,nic.index),(6,nic.index6)) if index and v in ips and v in gateways]
        if routes:
            result.append(dict(name=nic.name,id=nic.uid.decode('ascii').lower(),routes=routes,
                               kind='wifi' if nic.kind==71 else 'lan',**routes[0]))
    return sorted(result,key=lambda v:v['name'].casefold())


def family_overrides(settings,nics,mode,profile,bindings):
    """Apply session-only DNS defaults. Never rewrite tunnel addresses or custom DNS."""
    policy=settings.get('pulse_family','auto')
    if policy=='manual' or settings.get('use_dns_object')=='true':return {}
    if policy=='ipv4':
        result=dict(direct_dns_disable_ipv6='true',remote_dns_disable_ipv6='true',
                    outbound_domain_strategy='ipv4_only')
        if settings.get('domain_strategy') in ('ipv6_only','prefer_ipv6'):
            result['domain_strategy']='ipv4_only'
        return result
    if policy!='auto' or settings.get('outbound_domain_strategy') or settings.get('domain_strategy'):return {}
    vpn=bindings.get('vpn_uplink_interface','')
    families={r['family'] for n in nics for r in n['routes']}
    bound={r['family'] for n in nics if n['name']==vpn for r in n['routes']} if vpn else families
    result={}
    if bound=={4}:result['outbound_domain_strategy']='ipv4_only'
    if families=={4}:
        result['direct_dns_disable_ipv6']='true'
        if (mode=='tun' and settings.get('vpn_ipv6')=='false' and
            profile not in ('wireguard','openvpn','ikev2','masque','masque-client','custom')):
            result['remote_dns_disable_ipv6']='true'
    return result


def bind_socket(sock,n):
    if n.get('family')==6:
        sock.setsockopt(socket.IPPROTO_IPV6,31,n['index'])
    else:
        sock.setsockopt(socket.IPPROTO_IP,31,socket.htonl(n['index']))
    sock.bind((n['ip'],0))


def probe(n):
    # Direct, explicitly requested, fixed destinations. No profile or OS proxy.
    denied=False
    for host in ('www.gstatic.com','connectivitycheck.gstatic.com'):
        try:
            family=socket.AF_INET6 if n.get('family')==6 else socket.AF_INET
            addr=socket.getaddrinfo(host,443,family,socket.SOCK_STREAM)[0][4]
            t=time.monotonic()
            with socket.socket(family,socket.SOCK_STREAM) as sock:
                sock.settimeout(3)
                bind_socket(sock,n)
                sock.connect(addr)
                with ssl.create_default_context().wrap_socket(sock,server_hostname=host) as tls:
                    tls.sendall(f'GET /generate_204 HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n'.encode())
                    with http.client.HTTPResponse(tls) as res:
                        res.begin()
                        if res.status==204:
                            return dict(id=n['id'],ip=n['ip'],ms=round((time.monotonic()-t)*1000))
        except (OSError,http.client.HTTPException) as error:
            if getattr(error,'winerror',None)==10013:denied=True
    result=dict(id=n['id'],ip=n['ip'],ms=None)
    if denied:result['error']='accessDenied'
    return result


def check(nics):
    with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
        return list(pool.map(probe,[dict(route,id=n['id']) for n in nics for route in n.get('routes',[n])]))


def resolve(rule,key,nics):
    name=rule.get(key,'')
    uid=rule.get(key+'Id','')
    if not name:return ''
    for nic in nics:
        if (uid==nic['id'] if uid else name==nic['name']):return nic['name']
    return None


def view(settings,plan,nics):
    data=advanced.current(settings,[])
    if plan:
        data.update(plan)
    for r,key in [(data,'vpn')]+[(r,k) for r in data['rules'] for k in ('interface','backup')]:
        name=resolve(r,key,nics)
        if name:r[key]=name
    data.update(adapters=nics,interfaces=[n['name'] for n in nics])
    return data


def normalize(v):
    v=advanced.app_name(v).replace('/','\\')
    if any(ord(c)<32 for c in v) or ntpath.basename(v).lower()=='.exe':raise ValueError()
    if '\\' in v or ':' in v:
        if len(v)<4 or not v[0].isalpha() or v[1:3]!=':\\' or ':' in v[2:] or ntpath.normpath(v)!=v:
            raise ValueError()
    return v


def overlaps(a,b):
    a,b=a.casefold(),b.casefold()
    return a==b or (('\\' not in a or '\\' not in b) and ntpath.basename(a)==ntpath.basename(b))


def prepare(q,nics,previous=None):
    # Only resolve identities from local inventory. Never trust caller supplied aliases.
    auto=q.get('autoFailover',False)
    if type(auto) is not bool:raise ValueError()
    plan={'vpn':'','rules':[],'autoFailover':auto}
    def remember(obj,key,target):
        if not obj.get(key):return
        name=resolve(obj,key,nics)
        if not name:
            # A saved, temporarily absent adapter can be paused or given a backup.
            prior=previous or {}
            for saved in [prior]+prior.get('rules',[]):
                if (saved.get(key)==obj[key] and saved.get(key+'Id') and
                        saved[key+'Id']==obj.get(key+'Id')):
                    target[key]=saved[key]
                    target[key+'Id']=saved[key+'Id']
                    return
            raise Unavailable(obj[key])
        target[key]=name
        target[key+'Id']=next(n['id'] for n in nics if n['name']==name)
    remember(q,'vpn',plan)
    if len(q['rules'])>128:raise ValueError()
    seen=[]
    apps=[normalize(a) for a in q['apps'].splitlines() if a.strip()]
    selected=apps if q['mode']!='off' else []
    for item in q['rules']:
        app=normalize(item['app'])
        if any(overlaps(app,other) for other in seen):raise ValueError()
        if item.get('enabled',True) and any(overlaps(app,other) for other in selected):raise ValueError()
        seen.append(app)
        rule=dict(app=app,enabled=item.get('enabled',True))
        if type(rule['enabled']) is not bool or not item['interface']:raise ValueError()
        if item.get('dns'):
            from path_control import resolver
            rule['dns']=resolver(item['dns'])
        remember(item,'interface',rule)
        remember(item,'backup',rule)
        if rule['interface']==rule.get('backup'):raise ValueError()
        plan['rules'].append(rule)
    effective={**q,'apps':'\n'.join(apps),'vpn':plan['vpn'],'rules':[r for r in plan['rules'] if r['enabled']]}
    known=[n['name'] for n in nics]+[r['interface'] for r in plan['rules']]+[plan['vpn']]
    return advanced.split(effective,known),plan


def requires_editable_route(settings,bindings,chosen):
    return bool(chosen or bindings['vpn_uplink_interface'] or
                (settings.get('tun_engine','sing-box')=='sing-box' and
                 settings.get('split_tunnel_mode') in ('include','exclude')))


class PathConflict(ValueError):
    pass


def compile_paths(settings,plan,nics):
    if not plan:
        plan={'vpn':settings.get('vpn_uplink_interface',''),
              'rules':[json.loads(v) for v in json.loads(settings.get('app_uplink_rules') or '[]')]}
    # Classic imports and restored snapshots may predate the UI overlap checks.
    selected=[]
    if settings.get('split_tunnel_mode') in ('include','exclude'):
        selected=[normalize(app) for app in json.loads(settings.get('split_tunnel_apps') or '[]') if app.strip()]
        if not selected:raise PathConflict()
    active=[]
    for rule in plan['rules']:
        if not rule.get('enabled',True):continue
        app=normalize(rule['app'])
        if any(overlaps(app,item) for item in selected+active):raise PathConflict()
        active.append(app)
    if (active or plan.get('vpn')) and settings.get('tun_engine','sing-box')!='sing-box':
        raise PathConflict()
    vpn=resolve(plan,'vpn',nics)
    if vpn is None:raise Unavailable(plan['vpn'])
    rows=[]
    used=[]
    for rule in plan['rules']:
        if not rule.get('enabled',True):continue
        name=resolve(rule,'interface',nics)
        fallback=not name
        if fallback:name=resolve(rule,'backup',nics)
        if not name:raise Unavailable(rule['interface'])
        rows.append(json.dumps(dict(app=rule['app'],interface=name)))
        used.append(dict(app=rule['app'],name=name,fallback=fallback))
    bindings=dict(vpn_uplink_interface=vpn,app_uplink_rules=json.dumps(rows))
    # The bundled engine's Include catch-all also applies to the mixed
    # listener used for verification. Match just the packaged worker's full
    # path in the disposable TUN database. Never include a Python interpreter.
    worker=sys.executable
    if ntpath.basename(worker).casefold()=='pulsebridge.exe':
        mode=settings.get('split_tunnel_mode','off')
        if any(overlaps(worker,a) for a in active) or (
                mode=='exclude' and any(overlaps(worker,a) for a in selected)):
            raise PathConflict()
        if mode=='include' and settings.get('tun_engine','sing-box')=='sing-box':
            if not any(overlaps(worker,a) for a in selected):
                bindings['split_tunnel_apps']=json.dumps(selected+[worker])
    return bindings,used

class PathMonitor:
    """Require repeated, identical observations. Never invent an adapter."""
    def __init__(self, settings, plan, bindings, nics, now, cooldown=0):
        self.settings=settings
        self.plan=plan
        self.bindings=bindings
        self.last=now
        self.until=now+cooldown
        self.target=None
        self.count=0
        self.missing=set()
        self.identities=self.used(bindings,nics)
        self.enabled=bool(plan and plan.get('autoFailover') is True
                          and settings.get('kill_switch')!='true'
                          and settings.get('tun_engine','sing-box')=='sing-box'
                          and any(r.get('enabled',True) and r.get('backupId') for r in plan['rules']))

    @staticmethod
    def used(bindings,nics):
        names={json.loads(r)['interface'] for r in json.loads(bindings['app_uplink_rules'])}
        names.add(bindings['vpn_uplink_interface'])
        return {(n['name'],n['id']) for n in nics if n['name'] in names}

    def sample(self,nics,now):
        if now-self.last<4:return
        gap=now-self.last
        self.last=now
        self.missing=self.identities-{(n['name'],n['id']) for n in nics}
        if gap>15:self.target=None
        if not self.enabled or now<self.until:return
        try:
            bindings,_=compile_paths(self.settings,self.plan,nics)
        except Unavailable:
            self.target=None
            return
        if bindings==self.bindings:
            self.target=None
            return
        if bindings!=self.target:
            self.target=bindings
            self.count=0
        self.count+=1
        if self.count>=3:
            self.target=None
            self.until=now+60
            return bindings
