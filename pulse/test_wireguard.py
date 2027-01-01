import unittest,json
from unittest.mock import patch
import wireguard_runtime as wg
import bridge

class WireGuardTests(unittest.TestCase):
 def test_alias_and_address_required(self):
  row=dict(type='wireguard',name='Home',outbound_json=json.dumps(dict(address=['10.1.1.7/32'])))
  self.assertEqual(wg.match(row,{'home':'10.1.1.7'}),'home')
  self.assertFalse(wg.match(row,{'other':'10.1.1.7','Home':'10.1.1.8'}))
  with patch.object(bridge,'rows',{42:row},create=True),patch.object(wg,'running',return_value={'Home':'10.1.1.7'}):
   with self.assertRaises(RuntimeError):bridge.Session(42).start()
 def test_diagnostic_isolation(self):
  saved={'adblock_enable':'true','resolver_8':'10.1.1.1','remote_dns':'https://example.org/dns-query'}
  for windows in (True,False):
   test=wg.diagnostic_overrides(saved,8,windows)
   self.assertEqual(test['adblock_enable'],'false')
   self.assertEqual(test['direct_dns'],'local' if windows else saved['remote_dns'])
   self.assertEqual(test['app_uplink_rules'],'[]')
  self.assertEqual(saved['adblock_enable'],'true')
  self.assertNotIn('adblock_enable',wg.native_overrides(saved,8))
  self.assertEqual(wg.native_overrides(saved,8)['remote_dns'],'10.1.1.1')
 def test_dns(self):
  self.assertEqual(wg.policy({},1),'tunnel')
  self.assertEqual(wg.policy({'wg_1':'true'},1),'doh')
  self.assertEqual(wg.native_overrides({'resolver_1':'windows'},1)['direct_dns'],'local')
  self.assertEqual(wg.native_overrides({'resolver_1':'10.1.1.1'},1)['remote_dns'],'10.1.1.1')
  with self.assertRaises(ValueError):wg.native_overrides({'resolver_1':'bad'},1)
 def test_never_reuse_missing(self):
  with patch.object(bridge,'rows',{42:dict(type='wireguard')},create=True),patch.object(wg,'running',return_value={}):
   with self.assertRaises(RuntimeError):bridge.Session(42).start(reuse=True)
