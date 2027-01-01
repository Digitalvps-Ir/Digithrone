"""Resolve host-only network choices just before starting a Windows TUN."""
import concurrent.futures, ctypes as C, http.client, ipaddress, json, ntpath
import socket, ssl, time
import advanced


class Unavailable(ValueError):
    pass


def inventory():
    api=C.windll.iphlpapi
    size=C.c_ulong(16384)
    for _ in range(3):
        buf=C.create_string_buffer(size.value)
        code=api.GetAdaptersInfo(buf,C.byref(size))
        if code!=111:break
    if code:return []
    cur=C.cast(buf,C.POINTER(advanced.Adapter))
    result=[]
    while cur:
        nic=cur.contents
        cur=nic.next
        if nic.kind not in (6,71):continue
        luid=C.c_uint64()
        alias=C.create_unicode_buffer(257)
        if api.ConvertInterfaceIndexToLuid(nic.index,C.byref(luid)):continue
        if api.ConvertInterfaceLuidToAlias(C.byref(luid),alias,len(alias)):continue
        def usable(node):
            while node:
                try:
                    a=ipaddress.IPv4Address(node.addr.decode('ascii'))
                    if not (a.is_loopback or a.is_link_local or a.is_multicast or a.is_unspecified or int(a)==0xffffffff):
                        return str(a)
                except ValueError:pass
                node=C.cast(node.next,C.POINTER(advanced.Addr)).contents if node.next else None
            return ''
        ip,gw=usable(nic.ip),usable(nic.gateway)
        if ip and gw:
            result.append(dict(name=alias.value,id=nic.name.decode('ascii').lower(),index=nic.index,
                               kind='wifi' if nic.kind==71 else 'lan',ip=ip,gateway=gw))
    return sorted(result,key=lambda v:v['name'].casefold())


def probe(n):
    # Direct, explicitly requested, fixed destinations. No profile or OS proxy.
    for host in ('www.gstatic.com','connectivitycheck.gstatic.com'):
        try:
            addr=socket.gethostbyname(host)
            t=time.monotonic()
            with socket.socket(socket.AF_INET,socket.SOCK_STREAM) as sock:
                sock.settimeout(3)
                sock.setsockopt(socket.IPPROTO_IP,31,socket.htonl(n['index']))
                sock.bind((n['ip'],0))
                sock.connect((addr,443))
                with ssl.create_default_context().wrap_socket(sock,server_hostname=host) as tls:
                    tls.sendall(f'GET /generate_204 HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n'.encode())
                    with http.client.HTTPResponse(tls) as res:
                        res.begin()
                        if res.status==204:
                            return dict(id=n['id'],ip=n['ip'],ms=round((time.monotonic()-t)*1000))
        except (OSError,http.client.HTTPException):pass
    return dict(id=n['id'],ip=n['ip'],ms=None)


def check(nics):
    with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
        return list(pool.map(probe,nics))


def resolve(rule,key,nics):
    name=rule.get(key,'')
    uid=rule.get(key+'Id','')
    if not name:return ''
    for nic in nics:
        if (uid==nic['id'] if uid else name==nic['name']):return nic['name']
    return None


def view(settings,plan,nics):
    data=advanced.current(settings)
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
    plan={'vpn':'','rules':[]}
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
    if q['mode']!='off':seen.extend(apps)
    for item in q['rules']:
        app=normalize(item['app'])
        if any(overlaps(app,other) for other in seen):raise ValueError()
        seen.append(app)
        rule=dict(app=app,enabled=item.get('enabled',True))
        if type(rule['enabled']) is not bool or not item['interface']:raise ValueError()
        remember(item,'interface',rule)
        remember(item,'backup',rule)
        if rule['interface']==rule.get('backup'):raise ValueError()
        plan['rules'].append(rule)
    effective={**q,'apps':'\n'.join(apps),'vpn':plan['vpn'],'rules':[r for r in plan['rules'] if r['enabled']]}
    known=[n['name'] for n in nics]+[r['interface'] for r in plan['rules']]+[plan['vpn']]
    return advanced.split(effective,known),plan


def compile_paths(settings,plan,nics):
    if not plan:
        plan={'vpn':settings.get('vpn_uplink_interface',''),
              'rules':[json.loads(v) for v in json.loads(settings.get('app_uplink_rules') or '[]')]}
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
    return dict(vpn_uplink_interface=vpn,app_uplink_rules=json.dumps(rows)),used
