import json,socket,unittest
from unittest.mock import patch
import advanced

class AdvancedTests(unittest.TestCase):
 def setUp(self):
  self.settings=dict(mode='include',engine='sing-box',vpn='Wi-Fi',apps='voice.exe',
   rules=[dict(app='game.exe',interface='Ethernet')])
 def test_roundtrip(self):
  with patch.object(advanced,'interfaces',return_value=['Wi-Fi','Ethernet']):
   r=advanced.split(self.settings,advanced.interfaces())
   self.assertIsInstance(json.loads(r['app_uplink_rules'])[0],str)
   self.assertEqual(advanced.current(r),dict(self.settings,interfaces=advanced.interfaces()))
 def test_conflicts(self):
  for key,val in [('apps','GAME.EXE'),('rules',self.settings['rules']*2),('engine','zeltun'),('vpn','missing'),('apps','*'),('apps','')]:
   with self.assertRaises(ValueError):advanced.split({**self.settings,key:val},['Wi-Fi','Ethernet'])
 def test_ranges(self):
  self.assertEqual(advanced.validate(dict(vpn_private_ranges='192.0.2.0/24'))['vpn_private_ranges'],'["192.0.2.0/24"]')
  for key,val in [('vpn_tun_ipv6_cidr','10.0.0.1/24'),('vpn_private_ranges','192.0.2.1/24'),('dns_query_timeout','3.5'),('remote_api_key',''),('ntp_server_address','not/host'),('fragment_sleep','8-2')]:
   with self.assertRaises(ValueError):advanced.validate({key:val})
 def test_ports(self):
  self.assertEqual(advanced.port_check('0'),0)
  for n in ('-1','1','65536'):
   with self.assertRaises(ValueError):advanced.port_check(n)
  for typ in (socket.SOCK_STREAM,socket.SOCK_DGRAM):
   with socket.socket(socket.AF_INET,typ) as s:
    s.bind(('127.0.0.1',0))
    with self.assertRaises(OSError):advanced.port_check(s.getsockname()[1])
if __name__=='__main__':unittest.main()
