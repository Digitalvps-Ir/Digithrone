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

    def test_local_peer_only_on_pinned_gateway(self):
        nics=[dict(name='wifi',routes=[dict(ip='192.168.1.5',gateway='192.168.1.1')])]
        with patch.object(wg,'gateway_id',return_value='router'):
            pin=wg.local_peer('192.168.1.1:5001',self.doc,nics)
            d=dict(self.doc,digithrone_gateway=pin)
            selected=wg.select_peer(d,nics)
            self.assertEqual(selected['peers'][0]['address'],'192.168.1.1')
            self.assertEqual(selected['peers'][0]['port'],5001)
            self.assertEqual(selected['peers'][0]['allowed_ips'],d['peers'][0]['allowed_ips'])
            self.assertEqual(d['peers'][0]['address'],'example.org')
            self.assertIs(wg.select_peer(d,[]),d)
            self.assertIs(wg.select_peer(d,nics,'lan'),d)
            self.assertNotIn('digithrone_gateway',json.loads(wg.endpoint(selected)['config']))
        with patch.object(wg,'gateway_id',return_value='other'):
            self.assertIs(wg.select_peer(d,nics),d)
            self.assertEqual(wg.local_peer(pin['endpoint'],d,nics,pin),pin)
        self.assertIsNone(wg.local_peer('',d,nics,pin))

    def test_local_peer_rejects_unrelated_targets(self):
        nics=[dict(name='lan',routes=[dict(ip='192.168.1.2',gateway='192.168.1.1')])]
        for addr in ['192.168.1.2:1','1.1.1.1:9','192.168.1.1:65536','192.168.1.1:0','bad:2']:
            with self.assertRaises(wg.ProfileError):wg.local_peer(addr,self.doc,nics)
        with self.assertRaises(wg.ProfileError):wg.local_peer('192.168.1.1:1',dict(self.doc,peers=self.doc['peers']*2),nics)
        with patch.object(wg,'gateway_id',return_value=None):
            with self.assertRaises(wg.ProfileError):wg.local_peer('192.168.1.1:1',self.doc,nics)

    def test_tun_privilege_probe_can_finish_after_start(self):
        from native import Desktop
        desktop=Desktop.__new__(Desktop)
        with patch.object(desktop,'api',side_effect=[RuntimeError('412:needs_privileges'),dict(state='idle',capabilities={'tun':None}),{'tun':True}]) as api,patch('native.time.sleep'):
            self.assertTrue(desktop.modes('tun')['tun'])
            self.assertEqual(api.call_count,3)

    def test_no_replay_after_unrelated_error_or_denial(self):
        from native import Desktop
        desktop=Desktop.__new__(Desktop)
        for message,mode,count in [('409:tun_conflict','tun',1),('412:needs_privileges','system',1),('412:needs_privileges','tun',2)]:
            with patch.object(desktop,'api',side_effect=[RuntimeError(message),dict(state='idle',capabilities={'tun':False})]) as api:
                with self.assertRaises(RuntimeError):desktop.modes(mode)
                self.assertEqual(api.call_count,count)

    def test_shared_dns_is_opt_in_and_include_only(self):
        d=dict(self.doc,digithrone_shared_dns=True)
        self.assertTrue(wg.shared_dns(d,dict(split_tunnel_mode='include')))
        self.assertFalse(wg.shared_dns(self.doc,dict(split_tunnel_mode='include')))
        self.assertFalse(wg.shared_dns(d,dict(split_tunnel_mode='include',use_dns_object='true')))
        for mode in ['off','exclude']:
            self.assertFalse(wg.shared_dns(d,dict(split_tunnel_mode=mode)))
        self.assertNotIn('digithrone_shared_dns',json.loads(wg.endpoint(d)['config']))

    def test_gateway_editor_round_trip_away_from_home(self):
        pin=dict(endpoint='192.168.1.1:51820',identity='known')
        doc=dict(self.doc,digithrone_gateway=pin,digithrone_shared_dns=True)
        old=dict(type='wireguard',outbound_json=json.dumps(doc))
        q=dict(name='Travel',group=1,config=ws.editable_wireguard(doc),gateway=pin['endpoint'],includeDns='shared')
        with patch('uplinks.inventory',return_value=[]):
            saved=json.loads(ws.make(q,old,{})['outbound_json'])
            self.assertEqual(saved,doc)
            self.assertEqual(wg.select_peer(saved,[])['peers'],self.doc['peers'])
            clear=json.loads(ws.make(dict(q,gateway='',includeDns='default'),old,{})['outbound_json'])
            self.assertEqual(clear,self.doc)

    def test_privilege_probe_deadline(self):
        from native import Desktop
        desktop=Desktop.__new__(Desktop)
        with patch.object(desktop,'api',side_effect=RuntimeError('412:needs_privileges')) as api,patch('native.time.monotonic',side_effect=[0,7]):
            with self.assertRaises(RuntimeError):desktop.modes('tun')
            self.assertEqual(api.call_count,1)
