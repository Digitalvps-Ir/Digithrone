import base64, json, socket, tempfile, unittest
from pathlib import Path
from unittest.mock import patch
import bridge, controller, subscriptions, workspace as ws
import wireguard_runtime as wg

def key(n):
    return base64.b64encode(bytes([n])*32).decode()

class WireGuardTests(unittest.TestCase):
    def setUp(self):
        self.conf=f"""[Interface]
PrivateKey = {key(1)}
Address = 10.0.0.2/32
Address = fd01::2/128
ListenPort = 10242
DNS = 10.0.0.1, fd01::1
[Peer]
Endpoint = example.org:58123
PublicKey = {key(2)}
PresharedKey = {key(3)}
AllowedIPs = 10.0.0.0/24
AllowedIPs = fd01::/64
PersistentKeepalive = 25
"""
        self.doc=ws.wireguard(self.conf)

    def test_all_peers_and_bind(self):
        d=ws.wireguard(self.conf+f'[Peer]\nEndpoint=[2001:db8::1]:1234\nPublicKey={key(4)}\nAllowedIPs=10.0.1.0/24')
        out=json.loads(wg.endpoint(d,'Wi-Fi')['config'])
        self.assertEqual(out['listen_port'],10242)
        self.assertEqual(out['bind_interface'],'Wi-Fi')
        self.assertEqual(len(out['peers']),2)
        self.assertEqual(out['peers'][0]['allowed_ips'],['10.0.0.0/24','fd01::/64'])
        self.assertNotIn('digithrone_dns',out)
        self.assertEqual(d['digithrone_dns'],['10.0.0.1','fd01::1'])
        self.assertNotIn('bind_interface',d)
        txt=ws.editable_wireguard(d)
        for k in (1,3):self.assertNotIn(key(k),txt)
        self.assertEqual(ws.wireguard(txt,previous=d),d)

    def test_conflicting_or_missing_ranges(self):
        with self.assertRaises(ValueError):ws.wireguard(self.conf+'AllowedIPs=10.0.0.0/24')
        self.doc['peers'][0].pop('allowed_ips')
        with self.assertRaises(wg.ProfileError):wg.endpoint(self.doc)

    def test_dns_inheritance(self):
        self.assertEqual(wg.native_overrides({'resolver_2':'inherit'},2),{})
        self.assertEqual(wg.native_overrides({'resolver_2':'fd01::1'},2),dict(remote_dns='fd01::1',dns_final_out='remote'))
        self.assertEqual(wg.native_overrides({'resolver_2':'windows'},2)['direct_dns'],'local')
        self.assertNotIn('enable_dns_routing',wg.native_overrides({},1))
        with self.assertRaises(wg.ProfileError):wg.prepare(self.doc,{'resolver_1':'10.99.0.1'},1)
        with self.assertRaises(wg.ProfileError):wg.native_overrides({'resolver_1':'windows','use_dns_object':'true'},1)

    def test_external_session_does_not_authorize_reuse(self):
        with patch.object(bridge,'rows',{1:{'type':'wireguard'}},create=True),patch.object(wg,'running',return_value={'Home':('10.0.0.2',)}):
            with self.assertRaises(RuntimeError):bridge.Session(1).start()
            self.assertTrue(controller.blocked())

    def test_targets(self):
        self.assertEqual(wg.targets(self.doc),[])
        for target in ('127.0.0.1:80','10.0.1.1:443','example.org:443','10.0.0.1:65536'):
            with self.assertRaises(wg.ProfileError):wg.target(target,self.doc)
        self.assertEqual(wg.target('[fd01::1]:53',self.doc),'[fd01::1]:53')

    def test_subscription(self):
        self.assertEqual(json.loads(subscriptions.parse_all(self.conf)[0]['outbound_json']),self.doc)
        link=f"wg://{key(1)}@example.org:5555?publickey={key(2)}&address=10.0.0.2/32&allowedips=10.0.0.0/24#home"
        self.assertEqual(subscriptions.parse(link)['type'],'wireguard')

    def test_health_requires_current_core(self):
        with tempfile.TemporaryDirectory() as tmp:
            d=dict(self.doc,digithrone_probe='10.0.0.1:443')
            h=wg.Health(Path(tmp),d)
            self.addCleanup(h.close)
            with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
                for nonce,ms,expected in [('wrong',1,None),(h.nonce,34,34),(h.nonce,-1,-1)]:
                    s.sendto(json.dumps(dict(Nonce=nonce,MS=ms)).encode(),h.socket.getsockname())
                    self.assertEqual(h.sample(.1),expected)
                h.at-=40
                self.assertIsNone(h.sample())
