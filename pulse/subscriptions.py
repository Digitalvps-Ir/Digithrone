"""Explicit, atomic Pulse feed refreshes. URLs are never returned to the webview."""
import base64, hashlib, json, time, urllib.request, uuid
from urllib.parse import urlsplit, parse_qsl, unquote
import workspace as ws

LIMIT=2*1024*1024
def decode(s):
    s=''.join(s.split())
    return base64.b64decode(s+'='*(-len(s)%4),altchars=b'-_',validate=True).decode('utf8')

def parse(line):
    a=urlsplit(line)
    name=unquote(a.fragment)
    if a.scheme in ('wg','wireguard'):
        q={}
        for k,v in parse_qsl(a.query.replace('+','%2B'),keep_blank_values=True):
            k=k.lower().replace('_','')
            if k in q:raise ValueError()
            q[k]=v
        if set(q)-{'publickey','presharedkey','address','allowedips','dns','mtu','listenport','persistentkeepalive','persistentkeepaliveinterval'}:raise ValueError()
        if a.password or not a.hostname or not a.port or a.path not in ('','/'):raise ValueError()
        addr=ws.host(a.hostname)
        if any(any(c in v for c in '\n\r#;') for v in q.values()):raise ValueError()
        lines=['[Interface]','PrivateKey='+ws.key(unquote(a.username or '')),'Address='+q['address']]
        for k in ('dns','mtu','listenport'):
            if k in q:lines.append(k+'='+q[k])
        lines+=['[Peer]','Endpoint='+addr+':'+str(a.port),'PublicKey='+q['publickey'],'AllowedIPs='+q['allowedips']]
        if 'presharedkey' in q:lines.append('PresharedKey='+q['presharedkey'])
        if 'persistentkeepalive' in q or 'persistentkeepaliveinterval' in q:lines.append('PersistentKeepalive='+q.get('persistentkeepalive',q.get('persistentkeepaliveinterval')))
        kind='wireguard'
        d=ws.wireguard('\n'.join(lines))
    elif a.scheme=='ss':
        if a.query: raise ValueError()
        if '@' not in a.netloc:
            a=urlsplit('ss://'+decode(line[5:].split('#')[0]))
        user=unquote(a.netloc.rsplit('@',1)[0])
        method,password=(user if ':' in user else decode(user)).split(':',1)
        if method not in ('aes-128-gcm','aes-256-gcm','chacha20-ietf-poly1305') or not password:raise ValueError()
        kind='shadowsocks'
        d=dict(type=kind,method=method,password=password,server=ws.host(a.hostname),server_port=ws.number(a.port))
    elif a.scheme=='vmess':
        data=json.loads(decode(line[8:]))
        if data.get('net','tcp')!='tcp' or data.get('type','none') not in ('','none') or data.get('tls') not in (None,'','none'):raise ValueError()
        name=data.get('ps','')
        kind='vmess'
        d=dict(type=kind,server=ws.host(data['add']),server_port=ws.number(data['port']),uuid=str(uuid.UUID(data['id'])),packet_encoding='xudp')
        if data.get('scy','auto')!='auto':d['security']=data['scy']
        if int(data.get('aid') or 0):d['alter_id']=ws.number(data['aid'])
    elif a.scheme=='vless':
        pairs=parse_qsl(a.query,max_num_fields=40)
        q=dict(pairs)
        if len(pairs)!=len(q) or set(q)-set('security encryption type headerType path fp mode sni pbk sid host flow alpn spx'.split()):raise ValueError()
        net=q.get('type','tcp')
        sec=q.get('security','none')
        if net not in ('tcp','ws','xhttp') or sec not in ('tls','reality','none') or q.get('headerType','none')!='none':raise ValueError()
        kind='xrayvless'
        h=ws.host(a.hostname)
        v=dict(address=h,port=ws.number(a.port),id=str(uuid.UUID(a.username)),encryption=q.get('encryption','none'))
        if q.get('flow'):v['flow']=q['flow']
        stream=dict(network=net,security=sec)
        if sec!='none':
            opts=dict(serverName=ws.host(q['sni']) if q.get('sni') else '')
            if 'fp' in q:opts['fingerprint']=q['fp']
            if sec=='reality':
                opts.update(password=q['pbk'],shortId=q.get('sid',''))
                if 'spx' in q:opts['spiderX']=q['spx']
            elif 'alpn' in q:opts['alpn']=q['alpn'].split(',')
            stream[sec+'Settings']=opts
        if net in ('ws','xhttp'):
            opt=dict(path=q.get('path','/'))
            if 'host' in q:opt['host']=ws.host(q['host'])
            if net=='xhttp':opt['mode']=q.get('mode','auto')
            stream[net+'Settings']=opt
        d=dict(protocol='vless',settings=v,streamSettings=stream)
    else: raise ValueError()
    return dict(type=kind,name=(name.strip() or kind)[:160],outbound_json=json.dumps(d))

def parse_all(text):
    text=text.strip()
    if '://' not in text and not text.lower().startswith('[interface]'):text=decode(text)
    if text.lstrip().lower().startswith('[interface]'):
        return [dict(type='wireguard',name='WireGuard',outbound_json=json.dumps(ws.wireguard(text)))]
    result={}
    for line in text.splitlines():
        if not line.strip():continue
        row=parse(line.strip())
        result.setdefault(row['outbound_json'],row)
        if len(result)>512:raise ValueError()
    if not result:raise ValueError()
    return list(result.values())

class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self,*args):raise ValueError()

def fetch(url):
    u=urlsplit(url)
    if u.scheme!='https' or not u.hostname or u.username or u.password or len(url)>8192:raise ValueError()
    request=urllib.request.Request(url,headers={'User-Agent':'DigiThrone-Pulse/2.7'})
    with urllib.request.build_opener(NoRedirect()).open(request,timeout=12) as res:
        if res.status!=200:raise ValueError()
        content=res.read(LIMIT+1)
    if len(content)>LIMIT:raise ValueError()
    return parse_all(content.decode('utf-8-sig'))

def origin(db):
    if not any(r[1]=='url' for r in db.execute('pragma table_info(groups)')):return {}
    return {str(i):u for i,u in db.execute("select id,url from groups where url like 'https://%'")}

def digest(url):return hashlib.sha256(url.encode()).hexdigest()

def inventory(db,state):
    feeds=state.get('feeds',{})
    links=origin(db)
    return [dict(id=i,name=n,updated=feeds.get(str(i),{}).get('time'),added=bool(feeds.get(str(i),{}).get('new')))
            for i,n in db.execute('select id,name from groups') if str(i) in feeds or str(i) in links]

def apply(db,state):
    skipped=0
    links=origin(db)
    for k,f in state.get('feeds',{}).items():
        gid=int(k)
        if f['new']:
            if db.execute('select 1 from groups where id=?',(gid,)).fetchone():
                skipped+=1
                continue
        elif k not in links or digest(links[k])!=f['signature']:
            skipped+=1
            continue
        ids=[r['id'] for r in f['rows']]
        if any(db.execute('select 1 from profiles where id=? and gid<>?',(i,gid)).fetchone() for i in ids):
            skipped+=1
            continue
        if f['new']:db.execute('insert into groups(id,name,profiles_json) values(?,?,?)',(gid,f['name'],'[]'))
        db.execute('delete from profiles where gid=?',(gid,))
        db.executemany('insert into profiles(id,name,type,gid,outbound_json) values(:id,:name,:type,:gid,:outbound_json)',f['rows'])
        db.execute('update groups set profiles_json=? where id=?',(json.dumps(ids),gid))
    return skipped

def update(db,q):
    state=ws.read()
    feeds=state.setdefault('feeds',{})
    links=origin(db)
    op=q['op']
    gid=int(q.get('id',0))
    k=str(gid)
    if op=='addfeed':
        url=q['url'].strip()
        name=q['name'].strip()
        if not name or len(name)>100 or url in links.values() or any(v.get('url')==url for v in feeds.values()):raise ValueError()
        gid=max([100000,*map(int,feeds),*(i for i, in db.execute('select id from groups'))])+1
        k=str(gid)
        entry=dict(new=True,url=url,name=name)
    else:
        entry=feeds.get(k,dict(new=False))
        url=entry.get('url') or links[k]
        if entry.get('signature',digest(url))!=digest(url):raise ValueError()
    if any(v.get('row') and v['row']['gid']==gid for v in state.get('profiles',{}).values()):raise ValueError()
    if op=='resetfeed':
        del feeds[k]
    else:
        rows=fetch(url)
        known={(r['type'],r['name']):r['id'] for r in db.execute('select * from profiles where gid=?',(gid,))}
        seq=max([1000000,*map(int,state.get('profiles',{})),*(i for i, in db.execute('select id from profiles'))])
        for r in rows:
            i=known.pop((r['type'],r['name']),None)
            if i is None:
                seq+=1
                i=seq
            r.update(id=i,gid=gid)
        entry.update(rows=rows,time=int(time.time()),signature=digest(url))
        feeds[k]=entry
    ws.write(state)
    return gid
