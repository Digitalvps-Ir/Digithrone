import json, unittest
import uplinks as u


class Paths(unittest.TestCase):
    def setUp(self):
        self.nic=[dict(name='Wi-Fi',id='w'),dict(name='LAN',id='e')]
        self.rule=dict(app='game.exe',interface='LAN',backup='Wi-Fi')
        self.q=dict(vpn='',mode='off',apps='',engine='sing-box',rules=[self.rule])

    def test_rename_and_backup(self):
        settings,plan=u.prepare(self.q,self.nic)
        self.nic[1]['name']='USB Ethernet'
        vals,chosen=u.compile_paths(settings,plan,self.nic)
        self.assertEqual(chosen,[dict(name='USB Ethernet',app='game.exe',fallback=False)])
        self.assertEqual(json.loads(json.loads(vals['app_uplink_rules'])[0])['interface'],'USB Ethernet')
        self.nic[1]=dict(name='LAN',id='other')
        self.assertTrue(u.compile_paths(settings,plan,self.nic)[1][0]['fallback'])
        with self.assertRaises(u.Unavailable):u.compile_paths(settings,plan,[])

    def test_pause_while_unplugged(self):
        _,old=u.prepare(self.q,self.nic)
        edit=dict(self.q,rules=[dict(old['rules'][0],enabled=False)])
        with self.assertRaises(u.Unavailable):u.prepare(edit,self.nic[:1])
        settings,plan=u.prepare(edit,self.nic[:1],old)
        self.assertEqual(settings['app_uplink_rules'],'[]')
        self.assertFalse(plan['rules'][0]['enabled'])

    def test_strict_and_paused(self):
        self.rule.pop('backup')
        settings,plan=u.prepare(self.q,self.nic)
        with self.assertRaises(u.Unavailable):u.compile_paths(settings,plan,self.nic[:1])
        self.rule.update(enabled=False)
        settings,plan=u.prepare(self.q,self.nic)
        self.assertEqual(u.compile_paths(settings,plan,[])[1],[])
        self.assertEqual(settings['app_uplink_rules'],'[]')

    def test_legacy_and_vpn(self):
        self.q.update(vpn='Wi-Fi')
        settings,plan=u.prepare(self.q,self.nic)
        self.assertEqual(u.compile_paths(settings,None,self.nic)[0]['vpn_uplink_interface'],'Wi-Fi')
        with self.assertRaises(u.Unavailable):u.compile_paths(settings,plan,self.nic[1:])

    def test_conflicting_rules(self):
        for extra in ['Game.exe',r'C:\Games\GAME.exe','C:/Games/Game.exe',r'..\hack.exe','bad*.exe']:
            with self.assertRaises(ValueError):
                u.prepare(dict(self.q,rules=[self.rule,dict(app=extra,interface='Wi-Fi')]),self.nic)
        with self.assertRaises(ValueError):
            u.prepare(dict(self.q,mode='include',apps=r'D:\App\Game.exe'),self.nic)
        with self.assertRaises(ValueError):
            u.prepare(dict(self.q,rules=[dict(self.rule,backup='LAN')]),self.nic)

    def test_paused_path_never_overrides_split(self):
        for mode in ('include','exclude'):
            q=dict(self.q,mode=mode,apps='C:/games/GAME.EXE',rules=[dict(self.rule,enabled=False)])
            s,p=u.prepare(q,self.nic)
            self.assertEqual(u.compile_paths(s,p,self.nic)[1],[])
            p['rules'][0]['enabled']=True
            with self.assertRaises(u.PathConflict):u.compile_paths(s,p,self.nic)
            with self.assertRaises(ValueError):u.prepare(dict(q,rules=[self.rule]),self.nic)

    def test_legacy_plan_is_revalidated(self):
        s,p=u.prepare(self.q,self.nic)
        for saved in [p,None]:
            for mode in ('include','exclude'):
                for apps in [[],['Game.exe'],['D:/games/GAME.exe']]:
                    settings=dict(s,split_tunnel_mode=mode,split_tunnel_apps=json.dumps(apps))
                    with self.assertRaises(u.PathConflict):u.compile_paths(settings,saved,self.nic)
            with self.assertRaises(u.PathConflict):u.compile_paths(dict(s,tun_engine='zeltun'),saved,self.nic)
        p['rules'].append(dict(self.rule,app='D:/games/Game.exe'))
        with self.assertRaises(u.PathConflict):u.compile_paths(s,p,self.nic)

    def test_locked_route_must_not_silently_drop_split(self):
        for q,expected in [(dict(self.q,rules=[]),False),(self.q,True),
                (dict(self.q,rules=[],vpn='LAN'),True),
                (dict(self.q,rules=[],mode='include',apps='app.exe'),True),
                (dict(self.q,rules=[],mode='exclude',apps='app.exe'),True),
                (dict(self.q,rules=[],mode='include',apps='app.exe',engine='zeltun'),False)]:
            s,p=u.prepare(q,self.nic)
            self.assertEqual(u.requires_editable_route(s,*u.compile_paths(s,p,self.nic)),expected)

    def test_probe_access_denied_is_not_a_timeout(self):
        from unittest.mock import patch
        denial=PermissionError()
        denial.winerror=10013
        r=dict(id='x',ip='192.0.2.1')
        with patch.object(u.socket,'getaddrinfo',side_effect=denial):
            self.assertEqual(u.probe(r)['error'],'accessDenied')
        with patch.object(u.socket,'getaddrinfo',side_effect=TimeoutError()):
            self.assertEqual(u.probe(r),dict(r,ms=None))

    def test_include_verifies_the_proxy_without_changing_saved_apps(self):
        from unittest.mock import patch
        worker=r'C:\Program Files\DigiThrone\PulseBridge.exe'
        s,p=u.prepare(dict(self.q,mode='include',apps='Selected.exe'),self.nic)
        with patch.object(u.sys,'executable',worker):
            for nics in (self.nic,self.nic[:1]):
                binding,_=u.compile_paths(s,p,nics)
                self.assertEqual(json.loads(binding['split_tunnel_apps']),['Selected.exe',worker])
                self.assertEqual(json.loads(s['split_tunnel_apps']),['Selected.exe'])
            for app in ('PULSEBRIDGE.EXE',worker):
                dup=dict(s,split_tunnel_apps=json.dumps([app]))
                self.assertNotIn('split_tunnel_apps',u.compile_paths(dup,p,self.nic)[0])
                with self.assertRaises(u.PathConflict):
                    u.compile_paths(dict(dup,split_tunnel_mode='exclude'),p,self.nic)
                with self.assertRaises(u.PathConflict):
                    u.compile_paths(s,dict(p,rules=[dict(self.rule,app=app)]),self.nic)
        with patch.object(u.sys,'executable',r'C:\Python\python.exe'):
            self.assertNotIn('split_tunnel_apps',u.compile_paths(s,p,self.nic)[0])

    def test_distinct_paths(self):
        rules=[dict(app=f'{drive}:/test/app.exe',interface=nic['name']) for drive,nic in zip('CD',self.nic)]
        values,plan=u.prepare(dict(self.q,rules=rules),self.nic)
        self.assertEqual([c['name'] for c in u.compile_paths(values,plan,self.nic)[1]],['Wi-Fi','LAN'])
