"""Keep the user's Windows tunnel and a second WireGuard peer from racing."""
import ctypes as C
import ipaddress
import json
import winreg
from advanced import Adapter

def running():
    api=C.windll.iphlpapi
    size=C.c_ulong()
    for _ in range(3):
        buf=C.create_string_buffer(max(size.value,16384))
        size.value=len(buf)
        code=api.GetAdaptersInfo(buf,C.byref(size))
        if code==0:break
        if code==232:return {}
        if code!=111:raise OSError(code)
    else:raise OSError('adapter inventory changed')
    result={}
    cur=C.cast(buf,C.POINTER(Adapter))
    while cur:
        nic=cur.contents
        cur=nic.next
        if nic.kind!=53 or nic.ip.addr in (b'',b'0.0.0.0'):continue
        luid=C.c_uint64()
        alias=C.create_unicode_buffer(257)
        if api.ConvertInterfaceIndexToLuid(nic.index,C.byref(luid)):continue
        if api.ConvertInterfaceLuidToAlias(C.byref(luid),alias,len(alias)):continue
        try:
            with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE,
                'SYSTEM\\CurrentControlSet\\Services\\WireGuardTunnel$'+alias.value):
                result[alias.value]=nic.ip.addr.decode()
        except FileNotFoundError:pass
    return result

def match(row,active):
    if row['type']!='wireguard':return ''
    addresses={str(ipaddress.ip_interface(a).ip) for a in json.loads(row['outbound_json'])['address']}
    for alias,address in active.items():
        if alias.casefold()==row['name'].casefold() and address in addresses:return alias
    return ''

def policy(settings,i):
    return settings.get('resolver_'+str(i)) or ('doh' if settings.get('wg_'+str(i))=='true' else 'tunnel')

def diagnostic_overrides(settings,i,windows=False):
    # Only the explicit diagnostic session bypasses ordinary profile filtering.
    # Otherwise even a successful peer requires an unrelated remote adblock download.
    policy='windows' if windows else 'doh'
    return dict(native_overrides({**settings,'resolver_'+str(i):policy},i),
                adblock_enable='false',split_tunnel_mode='off',app_uplink_rules='[]',
                vpn_uplink_interface='',enable_tun_routing='false')

def native_overrides(settings,i):
    mode=policy(settings,i)
    if mode=='tunnel':return dict(dns_final_out='remote',use_dns_object='false',enable_dns_routing='false')
    if mode not in ('doh','windows'):
        return dict(remote_dns=str(ipaddress.IPv4Address(mode)),dns_final_out='remote',enable_dns_routing='false',use_dns_object='false')
    resolver='local' if mode=='windows' else settings['remote_dns']
    if mode=='doh' and not resolver.startswith('https://'):raise ValueError()
    return dict(direct_dns=resolver,dns_final_out='direct',enable_dns_routing='false',use_dns_object='false')
