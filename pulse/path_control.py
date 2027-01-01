"""Local, per-session control of the core's already declared adapter pairs."""
import hmac
import ipaddress
import json
import secrets
import socket
import time

import uplinks


def resolver(value):
    if not isinstance(value,str):raise ValueError()
    if not value.strip():return ''
    ip=ipaddress.IPv4Address(value.strip())
    if ip.is_unspecified or ip.is_loopback or ip.is_multicast or ip.is_link_local or int(ip)==0xffffffff:
        raise ValueError()
    return str(ip)


def build(plan,nics,selected,live):
    rows=[]
    for r,path in zip((r for r in plan['rules'] if r.get('enabled',True)),selected,strict=True):
        app=path['app']
        primary=path['name']
        backup=''
        if live and r.get('backupId'):
            primary=uplinks.resolve(r,'interface',nics) or r['interface']
            backup=uplinks.resolve(r,'backup',nics) or r['backup']
            if primary==backup:raise uplinks.PathConflict()
        rows.append(dict(App=app,Primary=primary,Backup=backup,
                         Secondary=bool(backup and path['fallback']),DNS=resolver(r.get('dns',''))))
    if any(r['Backup'] or r['DNS'] for r in rows):return rows
    return []


def vector(rows,selected):
    result=[]
    for r,p in zip(rows,selected,strict=True):
        if p['app']!=r['App'] or p['name'] not in (r['Primary'],r['Backup']) or not p['name']:
            raise ValueError('Changed adapter assignment')
        result.append('1' if p['name']==r['Backup'] else '0')
    return (''.join(result)+'\n').encode('ascii')


def receive(sock,size):
    data=bytearray()
    while len(data)<size:
        part=sock.recv(size-len(data))
        if not part:raise ConnectionError('Core disconnected')
        data.extend(part)
    return bytes(data)


class Channel:
    def __init__(self,rows):
        self.rows=rows
        self.listener=self.conn=None

    def open(self,folder,ipv4):
        self.listener=socket.socket(socket.AF_INET,socket.SOCK_STREAM)
        self.listener.setsockopt(socket.SOL_SOCKET,socket.SO_EXCLUSIVEADDRUSE,1)
        self.listener.bind(('127.0.0.1',0))
        self.listener.listen(4)
        self.nonce=secrets.token_hex(32)
        self.file=folder/'digithrone-paths.json'
        with self.file.open('x',encoding='utf8') as f:
            json.dump(dict(Rows=self.rows,IPv4=ipv4,Port=self.listener.getsockname()[1],Nonce=self.nonce),f)

    def attach(self,selected):
        deadline=time.monotonic()+6
        try:
            while time.monotonic()<deadline:
                self.listener.settimeout(max(.1,deadline-time.monotonic()))
                sock,_=self.listener.accept()
                sock.settimeout(2)
                try:
                    if hmac.compare_digest(receive(sock,65),(self.nonce+'\n').encode('ascii')):
                        self.conn=sock
                        self.select(selected)
                        return
                except OSError:
                    if self.conn is sock:raise
                finally:
                    if self.conn is not sock:sock.close()
            raise TimeoutError('Adapter controller did not attach')
        finally:
            self.file.unlink(missing_ok=True)
            self.listener.close()

    def select(self,selected):
        data=vector(self.rows,selected)
        self.conn.sendall(data)
        if receive(self.conn,len(data))!=data:raise ConnectionError('Adapter selection not acknowledged')

    def close(self):
        if self.conn:self.conn.close()
        if self.listener:self.listener.close()
