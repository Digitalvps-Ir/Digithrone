"""Private per-user changes, replayed against a read-only DigiThrone snapshot."""
import base64, ctypes as C, hashlib, ipaddress, json, os, tempfile, uuid
from pathlib import Path
import controller as ctl

class Blob(C.Structure):
    _fields_ = [('size', C.c_uint32), ('data', C.c_void_p)]

def protect(data, decrypt=False):
    buf = C.create_string_buffer(data)
    src, dst = Blob(len(data), C.addressof(buf)), Blob()
    api = C.windll.crypt32
    fn = api.CryptUnprotectData if decrypt else api.CryptProtectData
    if not fn(C.byref(src), None, None, None, None, 1, C.byref(dst)):
        raise OSError('Windows data protection unavailable')
    try:
        return C.string_at(dst.data, dst.size)
    finally:
        C.windll.kernel32.LocalFree(C.c_void_p(dst.data))

def file():
    return ctl.root / 'workspace.dpapi'

def read():
    if ctl.store is not None:return ctl.store.data()["workspace"]
    return json.loads(protect(file().read_bytes(), True)) if file().exists() else {}

def write(state):
    if ctl.store is not None:return ctl.store.set_state(state)
    data = protect(json.dumps(state).encode())
    with tempfile.NamedTemporaryFile(dir=ctl.root,delete=False) as f:
        f.write(data)
        f.flush()
        os.fsync(f.fileno())
    try:
        os.replace(f.name,file())
    finally:
        Path(f.name).unlink(missing_ok=True)

def fingerprint(row):
    return hashlib.sha256(json.dumps([row[k] for k in ('gid','name','type','outbound_json')]).encode()).hexdigest()

def target(kind,d):
    if kind=='wireguard': return d['peers'][0],'address','port'
    if kind=='xrayvless': return d['settings'],'address','port'
    if kind in ('vmess','shadowsocks'): return d,'server','server_port'
    raise ValueError()

def host(value):
    v=value.strip()
    if not v or len(v)>253: raise ValueError()
    try: return str(ipaddress.ip_address(v))
    except ValueError: pass
    import re
    v=v.encode('idna').decode()
    if not all(re.fullmatch(r'[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?',x) for x in v.split('.')): raise ValueError()
    return v

def number(n,lo=1,hi=65535):
    if not lo<=int(n)<=hi: raise ValueError()
    return int(n)

def key(s):
    if len(base64.b64decode(s,validate=True))!=32: raise ValueError()
    return s

def wireguard(text, metadata=None):
    import configparser
    c=configparser.ConfigParser(interpolation=None,inline_comment_prefixes=('#',';'))
    c.read_string(text.lstrip('\ufeff'))
    if set(c.sections())!={'Interface','Peer'} or c.defaults(): raise ValueError()
    a,p=c['Interface'],c['Peer']
    if set(a)-{'address','privatekey','mtu','dns','listenport'} or set(p)-{'publickey','presharedkey','allowedips','endpoint','persistentkeepalive'}:raise ValueError()
    if 'ListenPort' in a:number(a['ListenPort'],0)
    if metadata is not None and 'DNS' in a:
        for token in a['DNS'].split(','):
            try:resolver=ipaddress.IPv4Address(token.strip())
            except ValueError:continue
            if resolver.is_unspecified or resolver.is_multicast or resolver.is_loopback:continue
            metadata['resolver']=str(resolver)
            break
    h,port=p['Endpoint'].rsplit(':',1)
    peer=dict(address=host(h.strip('[]')),port=number(port),public_key=key(p['PublicKey']),
              allowed_ips=[str(ipaddress.ip_network(v.strip(),strict=False)) for v in p['AllowedIPs'].split(',')])
    if 'PresharedKey' in p: peer['pre_shared_key']=key(p['PresharedKey'])
    if 'PersistentKeepalive' in p: peer['persistent_keepalive_interval']=number(p['PersistentKeepalive'],0)
    return dict(type='wireguard',private_key=key(a['PrivateKey']),mtu=number(a.get('MTU',1420),576,9000),
                address=[str(ipaddress.ip_interface(v.strip())) for v in a['Address'].split(',')],peers=[peer])

def make(q,old,metadata=None):
    name=q['name'].strip()
    if not name or len(name)>160 or not name.replace(chr(8204),'').isprintable():raise ValueError()
    kind=old['type'] if old else q['kind']
    if old:
        d=json.loads(old['outbound_json'])
    elif kind=='wireguard':
        d=wireguard(q['config'],metadata)
    elif kind=='shadowsocks':
        if q['method'] not in ('aes-128-gcm','aes-256-gcm','chacha20-ietf-poly1305') or not q['secret']:raise ValueError()
        d=dict(type=kind,method=q['method'],password=q['secret'])
    elif kind=='vmess':
        d=dict(type=kind,uuid=str(uuid.UUID(q['secret'])),security='auto')
    elif kind=='xrayvless':
        d=dict(protocol='vless',settings=dict(id=str(uuid.UUID(q['secret'])),encryption='none'),streamSettings=dict(network='tcp',security='tls',tlsSettings=dict(serverName=host(q['sni'] or q['host']))))
    else: raise ValueError()
    if old or kind!='wireguard':
        o,h,p=target(kind,d)
        o[h],o[p]=host(q['host']),number(q['port'])
    return dict(name=name,type=kind,gid=int(q['group']),outbound_json=json.dumps(d))

def apply(db,state):
    skipped=0
    for identity,edit in state.get('profiles',{}).items():
        i=int(identity)
        orig=db.execute('select * from profiles where id=?',(i,)).fetchone()
        if (fingerprint(orig) if orig else None)!=edit['source']:
            skipped+=1
            continue
        row=edit['row']
        if row and not db.execute('select 1 from groups where id=?',(row['gid'],)).fetchone():
            skipped+=1
            continue
        if orig:
            gid=orig['gid']
            ids=json.loads(db.execute('select profiles_json from groups where id=?',(gid,)).fetchone()[0] or '[]')
            if not row or gid!=row['gid']:
                db.execute('update groups set profiles_json=? where id=?',(json.dumps([x for x in ids if x!=i]),gid))
        if not row:
            db.execute('delete from profiles where id=?',(i,))
            continue
        db.execute('''insert into profiles(id,type,name,gid,outbound_json) values(:id,:type,:name,:gid,:outbound_json)
                      on conflict(id) do update set name=excluded.name,gid=excluded.gid,outbound_json=excluded.outbound_json,
                      latency=0,ip_out='',test_country='',service_checks='' ''',dict(row,id=i))
        ids=json.loads(db.execute('select profiles_json from groups where id=?',(row['gid'],)).fetchone()[0] or '[]')
        if i not in ids:db.execute('update groups set profiles_json=? where id=?',(json.dumps(ids+[i]),row['gid']))
    if 'route' in state:
        if db.execute('select 1 from route_profiles where id=?',(state['route'],)).fetchone():
            db.execute("update settings set value=? where key='current_route_id'",(str(state['route']),))
        else:skipped+=1
    for rid,spec in state.get('rules',{}).items():
        row=db.execute('select raw_route from route_profiles where id=? and is_raw=1',(int(rid),)).fetchone()
        if not row or hashlib.sha256(row[0].encode()).hexdigest()!=spec['source']:
            skipped+=1
            continue
        route=json.loads(row[0])
        rules=route.setdefault('rules',[])
        pos=next((i for i,r in enumerate(rules) if r.get('action')!='sniff'),len(rules))
        rules[pos:pos]=spec['items']
        db.execute('update route_profiles set raw_route=? where id=?',(json.dumps(route),int(rid)))
    return skipped

def change(db,source,q):
    state=read()
    op=q['op']
    i=int(q.get('id',0))
    edits=state.setdefault('profiles',{})
    if op=='wgResolver':
        if q['value'] not in ('windows','doh','tunnel'):
            addr=ipaddress.IPv4Address(str(q['value']))
            if addr.is_multicast or addr.is_loopback or addr.is_unspecified:raise ValueError()
        if not db.execute("select 1 from profiles where id=? and type='wireguard'",(i,)).fetchone():raise ValueError()
        state.setdefault('wgResolvers',{})[str(i)]=q['value']
    elif op=='split':
        import uplinks
        state['split'],state['paths']=uplinks.prepare(q,uplinks.inventory(),state.get('paths'))
    elif op=='expert':
        import advanced
        if 'family' in q:
            if q['family'] not in ('auto','manual','ipv4'):raise ValueError()
            state['family']=q['family']
        state.setdefault('expert',{}).update(advanced.validate(q['values']))
    elif op=='listener':
        import advanced
        state['listener']=advanced.port_check(q['port'])
    elif op=='resetexpert':
        for name in ('expert','split','paths','listener','family'):state.pop(name,None)
    elif op=='resolver':
        from urllib.parse import urlsplit
        value=q['remote'].strip()
        address=q['direct'].strip()
        overrides={}
        if value:
            u=urlsplit(value)
            if u.scheme!='https' or not u.hostname or u.username or u.password or u.query or u.fragment or len(value)>1024:raise ValueError()
            host(u.hostname)
            if u.port is not None:number(u.port)
            overrides.update(remote_dns=value,use_dns_object='false')
        if address:
            overrides['direct_dns']='local' if address=='local' else str(ipaddress.IPv4Address(address))
        state['resolver']=overrides
    elif op in ('rule','unrule'):
        row=db.execute('select raw_route from route_profiles where id=? and is_raw=1',(i,)).fetchone()
        if not row:raise ValueError()
        spec=state.setdefault('rules',{}).setdefault(str(i),dict(source=hashlib.sha256(row[0].encode()).hexdigest(),items=[]))
        if op=='unrule':
            spec['items'].pop(number(q['index'],0,len(spec['items'])-1))
            if not spec['items']:del state['rules'][str(i)]
        else:
            field=q['field']
            value=q['value'].strip()
            if field=='ip_cidr':value=str(ipaddress.ip_network(value,strict=True))
            elif field in ('domain','domain_suffix'):value=host(value.lstrip('.')).lower()
            elif field=='port':value=number(value)
            elif field=='network':
                value=value.lower()
                if value not in ('tcp','udp'):raise ValueError()
            elif field in ('process_name','process_path'):
                import uplinks
                value=uplinks.normalize(value)
                if ('\\' in value)!=(field=='process_path'):raise ValueError()
            else:raise ValueError()
            rule={'action':'route',field:[value],'outbound':{'proxy':-1,'direct':-2}[q['via']]}
            if rule in spec['items'] or len(spec['items'])>=128:raise ValueError()
            spec['items'].insert(0,rule)
    elif op=='route':
        if not db.execute('select 1 from route_profiles where id=?',(i,)).fetchone():raise ValueError()
        state['route']=i
    elif op=='restore':
        edits.pop(str(i))
    elif op in ('new','edit','copy','remove'):
        old=None if op=='new' else db.execute('select * from profiles where id=?',(i,)).fetchone()
        if op!='new' and not old:raise ValueError()
        metadata={}
        row=None if op=='remove' else make(q,old,metadata)
        if row and not db.execute('select 1 from groups where id=?',(row['gid'],)).fetchone(): raise ValueError()
        if op in ('new','copy'):
            i=max([1000000,*source,*map(int,edits)])+1
        resolvers=state.setdefault('wgResolvers',{})
        if op=='copy' and str(q['id']) in resolvers:resolvers[str(i)]=resolvers[str(q['id'])]
        if op=='new' or not row:resolvers.pop(str(i),None)
        if 'resolver' in metadata:resolvers[str(i)]=metadata['resolver']
        if not row and i not in source:edits.pop(str(i))
        else: edits[str(i)]=dict(source=source.get(i),row=row)
    else:raise ValueError()
    write(state)
    return i
