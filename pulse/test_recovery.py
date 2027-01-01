import unittest
from unittest.mock import Mock,patch,call
import socket
import advanced, bridge, uplinks as u


class PathRecovery(unittest.TestCase):
    def setUp(self):
        self.nics=[dict(name='LAN',id='l'),dict(name='Wi-Fi',id='w')]
        q=dict(vpn='',mode='off',apps='',engine='sing-box',autoFailover=True,
               rules=[dict(app='game.exe',interface='LAN',backup='Wi-Fi')])
        self.settings,self.plan=u.prepare(q,self.nics)
        self.old,self.paths=u.compile_paths(self.settings,self.plan,self.nics)
        self.new,_=u.compile_paths(self.settings,self.plan,self.nics[1:])
        self.m=u.PathMonitor(self.settings,self.plan,self.old,self.nics,0)

    def test_debounce_and_resume(self):
        for t,nics in [(4,[]),(8,self.nics[1:]),(12,self.nics),(16,self.nics[1:]),
                       (20,self.nics[1:]),(70,self.nics[1:]),(71,self.nics[1:]),(74,self.nics[1:])]:
            self.assertIsNone(self.m.sample(nics,t))
        self.assertEqual(self.m.sample(self.nics[1:],78),self.new)
        m=u.PathMonitor(self.settings,self.plan,self.new,self.nics[1:],78,60)
        for t in range(82,146,4):self.assertIsNone(m.sample(self.nics,t))
        self.assertEqual(m.sample(self.nics,146),self.old)

    def test_denied(self):
        for s,p in [(dict(self.settings,kill_switch='true'),self.plan),
                    (self.settings,dict(self.plan,autoFailover=False)),
                    (self.settings,None)]:
            m=u.PathMonitor(s,p,self.old,self.nics,0)
            for t in range(4,40,4):self.assertIsNone(m.sample(self.nics[1:],t))
        for t in range(4,40,4):
            self.assertIsNone(self.m.sample([dict(self.nics[1],id='replacement')],t))

    def test_keep_tunnel_when_switching(self):
        for success in (True,False):
            with self.subTest(success=success),patch.multiple(bridge,settings=self.settings,
                    changes={'paths':self.plan},create=True),patch.object(bridge.wg,'running',return_value=[]),patch.object(bridge,'emit') as emit,patch.object(u,'inventory',return_value=self.nics[1:]),patch.object(bridge,'Session') as session:
                old=Mock(i=42,mode='tun',monitor=self.m,chosen=self.paths,bindings=self.old,port=1)
                vpn=Mock()
                vpn.reserved.return_value=False
                if not success:old.channel.select.side_effect=ConnectionError()
                self.assertIs(bridge.rebind(old,self.new,vpn),old)
                old.channel.select.assert_called_once()
                session.assert_not_called()
                old.close.assert_not_called()
                self.assertEqual(old.bindings,self.new if success else self.old)
                self.assertEqual(old.monitor.enabled,success)
                self.assertTrue(emit.call_args.kwargs['rebound' if success else 'pathControlLost'])

    def test_path_channel(self):
        import path_control as pc, tempfile, threading
        from pathlib import Path
        for bad in ('::1','127.0.0.1','224.0.0.1','0.0.0.0','169.254.1.2','255.255.255.255','localhost',1):
            with self.assertRaises(ValueError):pc.resolver(bad)
        self.assertEqual(pc.resolver(' 192.0.2.53 '),'192.0.2.53')
        rows=pc.build(self.plan,self.nics,self.paths,True)
        for invalid in ([],[dict(self.paths[0],name='VPN')],[dict(self.paths[0],app='other.exe')]):
            with self.assertRaises(ValueError):pc.vector(rows,invalid)
        with tempfile.TemporaryDirectory() as folder:
            c=pc.Channel(rows)
            c.open(Path(folder),True)
            seen=[]
            def worker():
                with socket.create_connection(c.listener.getsockname(),timeout=3) as s:
                    s.sendall((c.nonce+chr(10)).encode())
                    for _ in range(2):
                        seen.append(pc.receive(s,2))
                        s.sendall(seen[-1])
            thread=threading.Thread(target=worker,daemon=True)
            thread.start()
            try:
                c.attach(self.paths)
                self.assertFalse(c.file.exists())
                c.select(u.compile_paths(self.settings,self.plan,self.nics[1:])[1])
                thread.join(4)
                self.assertEqual(seen,[bytes([48,10]),bytes([49,10])])
            finally:c.close()

    def test_external_lease(self):
        with patch.object(bridge,'settings',self.settings,create=True),patch.object(bridge,'changes',{},create=True):
            old=Mock(i=1,mode='tun',monitor=self.m)
            vpn=Mock()
            vpn.reserved.return_value=True
            self.assertIs(bridge.rebind(old,self.new,vpn),old)
            old.close.assert_not_called()

    def test_ipv6_bind(self):
        s=Mock()
        u.bind_socket(s,dict(family=6,index=12,ip='2001:db8::1'))
        s.setsockopt.assert_called_once_with(socket.IPPROTO_IPV6,31,12)
        s.bind.assert_called_once_with(('2001:db8::1',0))

    def test_dns(self):
        raw='192.0.2.1 local.test alias.test\n2001:db8::1 local.test'
        values=dict(dns_predefined_rules=raw,ntp_outbound='proxy',core_box_underlying_dns='::1')
        saved=advanced.view(advanced.validate(values))['values']
        for k,v in values.items():self.assertEqual(saved[k],v)
        for k,v in [('ntp_outbound','unknown'),('dns_predefined_rules','127.0.0.1'),
                    ('dns_predefined_rules','user:token@host test'),('vpn_tun_ipv6_cidr','::1/96'),
                    ('core_box_underlying_dns','file:///tmp/config')]:
            with self.assertRaises(ValueError):advanced.validate({k:v})

    def test_auto_ipv4_preserves_tunnel_preference(self):
        n=[dict(name='LAN',routes=[dict(family=4)])]
        s={'vpn_ipv6':'false'}
        auto=u.family_overrides(s,n,'tun','vless',{})
        self.assertEqual(auto,dict(outbound_domain_strategy='ipv4_only',direct_dns_disable_ipv6='true',remote_dns_disable_ipv6='true'))
        for mode,typ in [('local','vless'),('tun','wireguard'),('tun','ikev2')]:
            self.assertNotIn('remote_dns_disable_ipv6',u.family_overrides(s,n,mode,typ,{}))
        self.assertNotIn('remote_dns_disable_ipv6',u.family_overrides(dict(s,vpn_ipv6='true'),n,'tun','vless',{}))
        self.assertEqual(s,{'vpn_ipv6':'false'})

    def test_auto_explicit_and_dual(self):
        v4=dict(name='LAN',routes=[dict(family=4)])
        v6=dict(name='Wi-Fi',routes=[dict(family=6)])
        for nics in ([],[v6],[v4,v6]):
            self.assertEqual(u.family_overrides({},nics,'tun','vless',{}),{})
        bound=u.family_overrides({},[v4,v6],'tun','vless',dict(vpn_uplink_interface='LAN'))
        self.assertEqual(bound,{'outbound_domain_strategy':'ipv4_only'})
        for s in (dict(domain_strategy='prefer_ipv6'),dict(outbound_domain_strategy='ipv6_only'),
                  dict(use_dns_object='true'),dict(pulse_family='manual')):
            self.assertEqual(u.family_overrides(s,[v4],'tun','vless',{}),{})
        self.assertEqual(u.family_overrides(dict(pulse_family='ipv4'),[v4,v6],'local','vless',{})['remote_dns_disable_ipv6'],'true')

    def test_raw_dns_order(self):
        import json,sqlite3,controller
        db=sqlite3.connect(':memory:')
        self.addCleanup(db.close)
        db.execute('create table route_profiles(id integer,raw_route text,is_raw integer,prevent_modifications integer)')
        sniff={'action':'sniff'}
        route={'action':'route','outbound':-1}
        for rid,rules in enumerate(([sniff,route],[sniff,route],[sniff,route],
                                    [dict(sniff,timeout='2s'),route],[sniff,{'action':'hijack-dns','protocol':'dns'}])):
            db.execute('insert into route_profiles values(?,?,?,?)',(rid,json.dumps({'rules':rules,'final':-1}),rid!=2,rid==1))
        before=dict(db.execute('select id,raw_route from route_profiles'))
        controller.prepare_dns_rules(db)
        after=dict(db.execute('select id,raw_route from route_profiles'))
        self.assertEqual(json.loads(after.pop(0)),{'rules':[route],'final':-1})
        before.pop(0)
        self.assertEqual(before,after)
