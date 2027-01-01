import unittest,sqlite3,tempfile,os
from unittest.mock import Mock
from pathlib import Path
import vault,winvpn,native

class PulseTests(unittest.TestCase):
 def test_profile_migration(self):
  with tempfile.TemporaryDirectory() as tmp:
   source=Path(tmp)/'original.db'
   dest=Path(tmp)/'pulse.dpapi'
   src=sqlite3.connect(source)
   src.execute('pragma journal_mode=WAL')
   for t in ['profiles','groups','settings','route_profiles']:src.execute('create table '+t+' (id int)')
   src.execute('insert into profiles values(27)')
   src.commit()
   snap=vault.snapshot(source,dest)
   snap.close();src.close();source.unlink()
   self.assertFalse(dest.read_bytes().startswith(b'SQLite'))
   snap=vault.snapshot(source,dest)
   self.assertEqual(snap.execute('select id from profiles').fetchone(),(27,))
   snap.close()
   dest.write_bytes(b'corrupt')
   with self.assertRaises(OSError):vault.snapshot(source,dest)
 def test_ports(self):
  a=native.port(udp=True)
  self.assertNotEqual(a,native.port((a,),udp=True))
 def test_dial_guard(self):
  lib=Mock()
  lib.vpn_count.return_value=1
  lib.vpn_name.return_value='sample'
  lib.vpn_phase.return_value=0
  lib.vpn_active.return_value=0
  m=winvpn.Manager(lib)
  m.list()
  q=dict(op='vpnDial',version=1,index=0)
  with self.assertRaises(ValueError):m.handle(q,lambda:False)
  q['confirmed']=True
  self.assertTrue(m.handle(q,lambda:True)['conflict'])
  lib.vpn_active.return_value=1
  self.assertTrue(m.handle(q,lambda:False)['conflict'])
  m.list()
  with self.assertRaises(ValueError):m.handle(q,lambda:False)
  lib.vpn_connect.assert_not_called()
 def test_no_inline_nul(self):
  lib=Mock()
  lib.vpn_phase.return_value=0
  m=winvpn.Manager(lib)
  with self.assertRaises(ValueError):m.handle(dict(op='vpnCreate',name='vpn',server='test',protocol='pptp',user='x',password='bad\x00',key=''),lambda:False)
  lib.vpn_create.assert_not_called()
