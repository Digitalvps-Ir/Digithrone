"""Run only in a disposable Windows Actions VM. No dial or external VPN host."""
import os,subprocess,tempfile,secrets,json
from pathlib import Path
import winvpn,native_import
if os.environ.get('GITHUB_ACTIONS')!='true' or os.environ.get('RUNNER_ENVIRONMENT')!='github-hosted':
    raise RuntimeError('Requires a disposable hosted worker')
vpn=winvpn.open_manager()
for protocol in ('pptp','l2tp'):
    name='PulseTest-'+secrets.token_hex(8)
    req=dict(op='vpnCreate',name=name,protocol=protocol,server='192.0.2.1',
             user='fixture',password=secrets.token_urlsafe(16),key=secrets.token_urlsafe(16) if protocol=='l2tp' else '')
    res=vpn.handle(req,lambda:False)
    assert res.get('created'),res.get('createError')
    assert any(p['name']==name for p in res['items'])
    assert vpn.handle(req,lambda:False)['createError']
    assert not vpn.reserved()
    print(protocol,'created, listed, prevented overwrite')
with tempfile.TemporaryDirectory() as t:
    pem=Path(t)/'ca.pem'
    subprocess.run(['openssl','req','-x509','-newkey','rsa:2048','-nodes','-keyout',os.devnull,
        '-out',str(pem),'-days','1','-subj','/CN=PulseTest'],check=True,stderr=subprocess.DEVNULL)
    samples={
      'openvpn':'client\ndev tun\nproto udp\nremote 127.0.0.1 11945\nremote-cert-tls server\n<ca>\n'+pem.read_text()+'</ca>\n<auth-user-pass>\nfixture\nfixture\n</auth-user-pass>\n',
      'ikev2':json.dumps(dict(outbounds=[dict(type='ikev2-client',tag='test',server='127.0.0.1',server_port=500,auth='psk',pre_shared_key='fixture-secret')])),
      'masque-client':json.dumps(dict(outbounds=[dict(type='masque-client',tag='test',server='127.0.0.1',server_port=443,username='user',password='fixture',path='/vpn',tls={'enabled':True})]))}
    for kind,text in samples.items():
        row=native_import.parse(text,Path('out/engine').resolve())
        assert row['type']==kind
        print('Verified native import',kind)
