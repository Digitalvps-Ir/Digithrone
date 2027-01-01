"""Run a synthetic full IPC round trip against the packaged worker on Windows."""
import base64, json, os, sqlite3, subprocess, tempfile
from pathlib import Path
with tempfile.TemporaryDirectory() as root:
    config=Path(root)/'Programs/DigiThrone/config'
    config.mkdir(parents=True)
    file=config/'throne.db'
    d=sqlite3.connect(file)
    d.executescript("""
    create table profiles(id integer primary key,name,type,gid,outbound_json,latency,ip_out,test_country,service_checks);
    create table groups(id integer primary key,name,profiles_json);
    insert into groups values(1,'Local','[]');
    create table settings(key text primary key,value text);
    insert into settings values('current_route_id','1'),('test_concurrent','1');
    create table route_profiles(id integer primary key,name,is_raw,raw_route);
    insert into route_profiles values(1,'Default',1,'{"rules":[],"final":-1}');
    """)
    d.close()
    original=file.read_bytes()
    def start():
        return subprocess.Popen([Path(__file__).resolve().parent/'out/PulseBridge.exe'],stdin=-1,stdout=-1,text=True,env=dict(os.environ,LOCALAPPDATA=root))
    def read():
        obj=json.loads(p.stdout.readline())
        assert not obj.get('fault') and not obj.get('offline'),obj.keys()
        return obj
    def send(**q):
        print('workspace:'+base64.b64encode(json.dumps(q).encode()).decode(),file=p.stdin,flush=True)
        return read()
    p=start()
    try:
        assert not read()['snapshot']['profiles']
        result=send(op='new',group=1,name='نمونه',kind='vmess',host='example.org',port=443,secret='00000000-0000-4000-8000-000000000001')
        i=result['changed']
        assert result['snapshot']['profiles'][0]['name']=='نمونه'
        assert send(op='inspect',id=i)['editor']['port']==443
        send(op='edit',id=i,group=1,name='Edited',host='example.net',port=8443)
        send(op='rule',id=1,field='domain',value='example.net',via='proxy')
    finally:
        p.stdin.close();p.wait(timeout=10)
    p=start()
    try:
        obj=read()['snapshot']
        assert obj['profiles'][0]['name']=='Edited' and obj['routeInfo'][0]['rules']==1
        assert send(op='inspect',id=i)['editor']['port']==8443
        assert not send(op='remove',id=i)['snapshot']['profiles']
        assert send(op='unrule',id=1,index=0)['snapshot']['routeInfo'][0]['rules']==0
    finally:
        p.stdin.close();p.wait(timeout=10)
    assert file.read_bytes()==original
    print('PASS: packaged create, inspect, edit, route, restart, delete, source integrity')
    file.unlink()
    p=start()
    try:
        snap=read()['snapshot']
        assert snap['routes']==1 and snap['count']==2
        assert 'items' in send(op='vpnList')['vpn']
    finally:
        p.stdin.close();p.wait(timeout=10)
    vault=Path(root)/'DigiThronePulseDesktop/digithrone-v3.dpapi'
    assert vault.exists() and not vault.read_bytes().startswith(b'SQLite')
    assert not (vault.parent/'workspace.dpapi').exists()
    vault.rename(Path(root)/'backup.dpapi')
    print('PASS: encrypted unified database survives removal of original DB')

    p=start()
    try:
        # The isolated user now has no classic database. The saved workspace
        # must still open and the bundled schema must permit editing.
        clean=read()['snapshot']
        assert clean['groups']==1 and clean['routes']==1 and not clean['profiles']
        new=send(op='new',group=1,name='Fresh',kind='shadowsocks',host='example.org',port=443,method='aes-256-gcm',secret='fixture')
        assert len(new['snapshot']['profiles'])==1 and not file.exists()
        assert send(op='resolver',direct='local',remote='https://1.1.1.1/dns-query')['snapshot']['resolver']['direct_dns']=='local'
    finally:
        p.stdin.close();p.wait(timeout=10)
    print('PASS: standalone launch without original database, add and configure DNS')
    p=start()
    try:
        read()
        info=send(op='viewSplit')['splitView']
        if info['adapters']:
            n=info['adapters'][0]
            send(op='split',mode='off',apps='',rules=[dict(app='game.exe',interface=n['name'])],vpn='',engine='sing-box',autoFailover=True)
            assert send(op='viewSplit')['splitView']['autoFailover'] is True
            assert send(op='viewSplit')['splitView']['rules'][0]['interfaceId']==n['id']
        send(op='split',mode='include',apps='app.exe',rules=[],vpn='',engine='sing-box')
        assert send(op='viewSplit')['splitView']['apps']=='app.exe'
        send(op='expert',family='ipv4',values=dict(dns_query_timeout='4s',ntp_outbound='proxy',dns_predefined_rules='::1 local.test'))
        assert send(op='viewExpert')['expertView']['family']=='ipv4'
        assert send(op='viewExpert')['expertView']['values']['dns_predefined_rules']=='::1 local.test'
        assert send(op='viewExpert')['expertView']['values']['dns_query_timeout']=='4s'
        assert send(op='listener',port='0')['snapshot']['listener']==0
        assert send(op='checkpoint')['snapshot']['hasRestore']
        send(op='resetexpert')
        assert send(op='restorePoint',confirmed=True)['snapshot']['hasRestore']
        assert send(op='viewSplit')['splitView']['apps']=='app.exe'
        send(op='resetexpert')
        assert send(op='viewSplit')['splitView']['apps']==info['apps']
        assert send(op='viewExpert')['expertView']['family']=='auto'
    finally:
        p.stdin.close();p.wait(timeout=10)
    print('PASS: split, advanced overrides, port and reset')
