"""WireGuard profile policy and independent, endpoint-only reachability."""
import ctypes as C
import ipaddress
import json
import secrets
import socket
import time
import winreg

class ProfileError(ValueError):pass

def running():
    # Enumerate both address families. A tunnel name is never authorization to reuse it.
    import uplinks
    api=C.windll.iphlpapi
    size=C.c_uint32(16384)
    for _ in range(3):
        buf=C.create_string_buffer(size.value)
        code=api.GetAdaptersAddresses(socket.AF_UNSPEC,0x0e,None,buf,C.byref(size))
        if code!=111:break
    if code==232:return {}
    if code:raise OSError(code)
    result={}
    cur=C.cast(buf,C.POINTER(uplinks.Adapter))
    while cur:
        nic=cur.contents
        cur=nic.next
        if nic.oper!=1 or not nic.name:continue
        try:
            with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE,
                'SYSTEM\\CurrentControlSet\\Services\\WireGuardTunnel$'+nic.name):
                result[nic.name]=tuple(uplinks.addresses(nic.addresses).values())
        except FileNotFoundError:pass
    return result

def policy(settings,i):
    return settings.get('resolver_'+str(i)) or ('doh' if settings.get('wg_'+str(i))=='true' else 'tunnel')

def native_overrides(settings,i):
    mode=policy(settings,i)
    if mode=='inherit':return {}
    if mode=='tunnel':return dict(dns_final_out='remote')
    if settings.get('use_dns_object')=='true':raise ProfileError('dns')
    if mode not in ('doh','windows'):
        return dict(remote_dns=str(ipaddress.ip_address(mode)),dns_final_out='remote')
    resolver='local' if mode=='windows' else settings['remote_dns']
    if mode=='doh' and not resolver.startswith('https://'):raise ProfileError('dns')
    return dict(direct_dns=resolver,dns_final_out='direct')

def covers(doc,ip):
    return any(ip in ipaddress.ip_network(c) for p in doc['peers'] for c in p.get('allowed_ips',[]))

def target(value,doc):
    try:
        h,port=value.strip().rsplit(':',1)
        ip=ipaddress.ip_address(h.strip('[]'))
        if not 1<=int(port)<=65535 or ip.is_multicast or ip.is_unspecified or ip.is_loopback or ip.is_link_local or '%' in h or not covers(doc,ip):raise ValueError()
        return ('['+str(ip)+']' if ip.version==6 else str(ip))+':'+str(int(port))
    except (TypeError,ValueError):raise ProfileError('target') from None

def targets(doc):
    # A restricted profile must opt into a probe inside its own network.
    if doc.get('digithrone_probe'):return [target(doc['digithrone_probe'],doc)]
    nets=[v for p in doc['peers'] for v in p.get('allowed_ips',[])]
    families={ipaddress.ip_interface(a).version for a in doc['address']}
    if '0.0.0.0/0' in nets and 4 in families:return ['1.1.1.1:443','9.9.9.9:443']
    if '::/0' in nets and 6 in families:return ['[2606:4700:4700::1111]:443','[2620:fe::fe]:443']
    return []

def shared_dns(doc,settings):
    # Windows can attribute a lookup to the DNS Client instead of the selected app.
    # Opt in per profile and leave the global split and DNS settings intact.
    return (doc.get('digithrone_shared_dns') is True and
            settings.get('split_tunnel_mode')=='include' and
            settings.get('use_dns_object')!='true')

def gateway_id(ip,source):
    # Only called for a current default gateway on its own IPv4 interface.
    import hashlib
    mac=(C.c_ubyte*8)()
    size=C.c_ulong(8)
    addr=lambda x: C.c_ulong(int.from_bytes(socket.inet_aton(x),'little'))
    rc=C.windll.iphlpapi.SendARP(addr(ip),addr(source),mac,C.byref(size))
    if rc or size.value!=6 or not any(mac[:6]) or mac[0]&1:return None
    return hashlib.sha256(bytes(mac[:6])).hexdigest()

def local_peer(value,doc,nics,previous=None):
    """Pin an optional gateway override. Imported profiles never opt in."""
    if not value:return None
    try:
        host,sep,port=value.strip().partition(':')
        ip=ipaddress.IPv4Address(host)
        if (len(doc['peers'])!=1 or not sep or not port.isascii() or not port.isdecimal()
            or not 1<=int(port)<=65535 or not any(ip in ipaddress.ip_network(c) for c in
               ('10.0.0.0/8','172.16.0.0/12','192.168.0.0/16'))):raise ValueError()
        if previous and previous.get('endpoint')==value:return previous
        routes=[r for n in nics for r in n['routes'] if r.get('gateway')==host]
        if len(routes)!=1:raise ValueError()
        identity=gateway_id(host,routes[0]['ip'])
        if identity:return dict(endpoint=value,identity=identity)
    except (ValueError,OSError):pass
    raise ProfileError('gateway')

def select_peer(doc,nics,binding=''):
    # Runtime-only replacement. The profile retains its original WAN endpoint.
    pin=doc.get('digithrone_gateway')
    if not pin or len(doc['peers'])!=1:return doc
    host,port=pin['endpoint'].split(':')
    for nic in nics:
        if binding and binding!=nic['name']:continue
        for route in nic['routes']:
            if route.get('gateway')!=host:continue
            try:identity=gateway_id(host,route['ip'])
            except OSError:continue
            if identity and identity==pin['identity']:
                return dict(doc,peers=[dict(doc['peers'][0],address=host,port=int(port))])
    return doc

def physical_binding(doc,nics):
    # Ask Windows before TUN owns default routes. UDP connect here sends no data.
    # Do not pin to a tunnel, to a stale IP, or to the wrong NIC for mixed peers.
    matches=set()
    for p in doc['peers']:
        try:
            addr=ipaddress.ip_address(p['address'])
            if addr.is_loopback:return ''
            with socket.socket(socket.AF_INET if addr.version==4 else socket.AF_INET6,socket.SOCK_DGRAM) as sock:
                sock.connect((str(addr),p['port']))
                source=sock.getsockname()[0]
            nic=next((n['name'] for n in nics if any(r['ip']==source for r in n['routes'])),None)
            if not nic:return ''
            matches.add(nic)
        except (OSError,ValueError):return ''
    return matches.pop() if len(matches)==1 else ''

def endpoint(doc,binding=''):
    # The legacy serializer rewrites AllowedIPs. Pass a typed endpoint through
    # the native raw endpoint API, only in the disposable session database.
    fields=('type','address','mtu','private_key','listen_port','peers','amnezia_wg','workers','udp_timeout')
    data={k:doc[k] for k in fields if k in doc}
    if data.get('type')!='wireguard' or not data.get('peers'):raise ProfileError('profile')
    for peer in data['peers']:
        if not peer.get('allowed_ips'):raise ProfileError('ranges')
        for prefix in peer['allowed_ips']:ipaddress.ip_network(prefix)
    if binding:data['bind_interface']=binding
    else:
        for version,field,loop in [(4,'inet4_bind_address','127.0.0.1'),(6,'inet6_bind_address','::1')]:
            try:addrs=[ipaddress.ip_address(p['address']) for p in data['peers']]
            except ValueError:break
            if all(a.version==version and a.is_loopback for a in addrs):data[field]=loop
    return dict(type='custom',subtype='outbound',config=json.dumps(data))

def prepare(doc,settings,i,binding=''):
    endpoint(doc,binding)
    mode=policy(settings,i)
    if mode not in ('windows','doh','tunnel','inherit') and not covers(doc,ipaddress.ip_address(mode)):
        raise ProfileError('dnsRange')
    return native_overrides(settings,i)

class Health:
    """Only non-secret reachability and timing are sent back by the current core."""
    def __init__(self,folder,doc):
        self.nonce=secrets.token_hex(32)
        self.socket=None
        self.at=0
        self.ms=None
        self.targets=targets(doc)
        if not self.targets:return
        sock=socket.socket(socket.AF_INET,socket.SOCK_DGRAM)
        self.socket=sock
        sock.bind(('127.0.0.1',0))
        sock.setblocking(False)
        (folder/'digithrone-wg.json').write_text(json.dumps(dict(Targets=self.targets,Nonce=self.nonce,Port=sock.getsockname()[1])),encoding='ascii')

    def sample(self,wait=0):
        if not self.socket:return None
        import select
        until=time.monotonic()+wait
        for _ in range(64):
            if not select.select([self.socket],[],[],max(0,until-time.monotonic()) if not self.at else 0)[0]:break
            try:
                packet,src=self.socket.recvfrom(512)
                r=json.loads(packet)
                if (src[0]=='127.0.0.1' and secrets.compare_digest(r['Nonce'],self.nonce)
                    and type(r['MS']) is int and -1<=r['MS']<=30000):
                    self.at=time.monotonic()
                    self.ms=r['MS']
            except (OSError,KeyError,ValueError,TypeError):continue
        if time.monotonic()-self.at>26:return None
        return self.ms

    def close(self):
        if self.socket:self.socket.close()
