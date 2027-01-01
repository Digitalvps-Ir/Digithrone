"""Typed Pulse overrides for the bundled Windows engine."""
import ctypes as C
import ipaddress
import json
import re
import socket

class Addr(C.Structure):
    _fields_=[('next',C.c_void_p),('addr',C.c_char*16),('mask',C.c_char*16),('ctx',C.c_ulong)]

class Adapter(C.Structure):
    pass
Adapter._fields_=[('next',C.POINTER(Adapter)),('combo',C.c_uint),('name',C.c_char*260),
                  ('desc',C.c_char*132),('len',C.c_uint),('mac',C.c_ubyte*8),
                  ('index',C.c_ulong),('kind',C.c_uint),('dhcp',C.c_uint),
                  ('cur',C.c_void_p),('ip',Addr),('gateway',Addr)]

def interfaces():
    import uplinks
    return [n['name'] for n in uplinks.inventory()]

def app_name(v):
    v=v.strip()
    if not v.lower().endswith('.exe') or len(v)>1024 or any(c in v for c in '*?"<>|\r\n\0'):raise ValueError()
    return v

def split(q,active):
    mode=q['mode']
    engine=q['engine']
    if mode not in ('off','include','exclude') or engine not in ('sing-box','zeltun'):raise ValueError()
    apps=[app_name(s) for s in q['apps'].splitlines() if s.strip()]
    if mode!='off' and not apps:raise ValueError()
    if len(set(s.casefold() for s in apps))!=len(apps):raise ValueError()
    vpn=q['vpn']
    if vpn and vpn not in active:raise ValueError()
    seen=set()
    rules=[]
    for rule in q['rules']:
        app=app_name(rule['app'])
        if rule['interface'] not in active or app.casefold() in seen:raise ValueError()
        if mode!='off' and app.casefold() in {s.casefold() for s in apps}:raise ValueError()
        seen.add(app.casefold())
        rules.append(json.dumps(dict(app=app,interface=rule['interface']),separators=(',',':'),ensure_ascii=False))
    if (vpn or rules) and engine!='sing-box':raise ValueError()
    return dict(split_tunnel_apps=json.dumps(apps),split_tunnel_mode=mode,
                vpn_uplink_interface=vpn,app_uplink_rules=json.dumps(rules),tun_engine=engine)

def current(settings,names=None):
    return dict(mode=settings.get('split_tunnel_mode','off'),engine=settings.get('tun_engine','sing-box'),
                vpn=settings.get('vpn_uplink_interface',''),interfaces=interfaces() if names is None else names,
                apps='\n'.join(json.loads(settings.get('split_tunnel_apps') or '[]')),
                rules=[json.loads(r) for r in json.loads(settings.get('app_uplink_rules') or '[]')])

choices={'ntp_outbound':['direct','proxy'],
         'domain_strategy':['','prefer_ipv4','prefer_ipv6','ipv4_only','ipv6_only'],
         'outbound_domain_strategy':['','prefer_ipv4','prefer_ipv6','ipv4_only','ipv6_only'],
         'xray_mux_xudp_proxy_udp443':['reject','allow','skip'],
         'mux_mode':['max_streams','max_connections']}
numbers={
         'h2_stream_receive_window':(0,2147483647),'h2_connection_receive_window':(0,2147483647),
         'h2_max_concurrent_streams':(0,65535),'quic_initial_packet_size':(0,65527),
         'mux_brutal_up_mbps':(0,100000),'mux_brutal_down_mbps':(0,100000),
         'xray_mux_xudp_concurrency':(0,1024)}
fields=['dns_predefined_rules','core_box_underlying_dns','h2_idle_timeout','h2_keep_alive_period','dns_query_timeout','dns_optimistic_timeout','ntp_interval','ntp_server_address',
        'vpn_tun_ipv4_cidr','vpn_tun_ipv6_cidr','vpn_private_ranges','fragment_size','fragment_sleep']
def validate(values):
    out={}
    for k,v in values.items():
        if k not in fields and k not in choices and k not in numbers:raise ValueError()
        v=v.strip()
        if k in choices:
            if v not in choices[k]:raise ValueError()
        elif k in numbers:
            a,b=numbers[k]
            if v and (not v.isdecimal() or not a<=int(v)<=b):raise ValueError()
        elif k=='dns_predefined_rules':
            import workspace
            if len(v)>32768 or len(v.splitlines())>512:raise ValueError()
            for line in v.splitlines():
                parts=line.partition('#')[0].split()
                if not parts:continue
                if len(parts)<2 or '%' in parts[0]:raise ValueError()
                ipaddress.ip_address(parts[0])
                for name in parts[1:]:workspace.host(name.rstrip('.'))
            v=json.dumps(v.splitlines())
        elif k=='core_box_underlying_dns':
            if v and v!='local':
                if '%' in v:raise ValueError()
                v=str(ipaddress.ip_address(v))
        elif k=='vpn_private_ranges':
            v=json.dumps([str(ipaddress.ip_network(x.strip(),strict=True)) for x in v.splitlines() if x.strip()])
        elif v:
            if k.startswith('vpn_tun'):
                ip=ipaddress.ip_interface(v)
                if '%' in v or ip.ip.is_loopback or ip.ip.is_link_local or ip.network.prefixlen==0:raise ValueError()
                if ip.version!=(4 if 'ipv4' in k else 6) or ip.ip.is_multicast or ip.ip.is_unspecified or '/' not in v:raise ValueError()
            elif k=='ntp_server_address':
                import workspace
                v=workspace.host(v)
            elif k.startswith('fragment_'):
                if not re.fullmatch(r'\d{1,5}(-\d{1,5})?',v):raise ValueError()
                if '-' in v and int(v.split('-')[0])>int(v.split('-')[1]):raise ValueError()
            elif not re.fullmatch(r'[1-9]\d{0,5}(ms|s|m|h)',v):raise ValueError()
        out[k]=v
    return out

def view(settings):
    values={k:settings.get(k,'') for k in [*fields,*numbers,*choices]}
    for k in ('vpn_private_ranges','dns_predefined_rules'):
        values[k]='\n'.join(json.loads(values[k] or '[]'))
    if not values['ntp_outbound']:values['ntp_outbound']='direct'
    return dict(values=values,choices=choices,numbers=numbers)

def port_check(value):
    if not str(value).isascii() or not str(value).isdecimal():raise ValueError()
    n=int(value)
    if n==0:return 0
    if not 1024<=n<=65535:raise ValueError()
    for typ in (socket.SOCK_STREAM,socket.SOCK_DGRAM):
        with socket.socket(socket.AF_INET,typ) as s:
            s.setsockopt(socket.SOL_SOCKET,socket.SO_EXCLUSIVEADDRUSE,1)
            s.bind(('127.0.0.1',n))
    return n
