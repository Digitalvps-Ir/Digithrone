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

    def test_distinct_paths(self):
        rules=[dict(app=f'{drive}:/test/app.exe',interface=nic['name']) for drive,nic in zip('CD',self.nic)]
        values,plan=u.prepare(dict(self.q,rules=rules),self.nic)
        self.assertEqual([c['name'] for c in u.compile_paths(values,plan,self.nic)[1]],['Wi-Fi','LAN'])
