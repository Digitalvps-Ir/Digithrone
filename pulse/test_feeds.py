import base64,sqlite3,tempfile,unittest
from unittest.mock import patch
from pathlib import Path
import defaults,workspace as ws,subscriptions as feeds

LINK='vless://00000000-0000-4000-8000-000000000001@edge.example.org:443?security=tls&type=ws&path=%2Fedge#Test'

class FeedTests(unittest.TestCase):
 def setUp(self):
  tmp=tempfile.TemporaryDirectory()
  self.addCleanup(tmp.cleanup)
  self.addCleanup(setattr,ws.ctl,'root',ws.ctl.root)
  ws.ctl.root=Path(tmp.name)
  self.db=d=sqlite3.connect(':memory:')
  self.addCleanup(d.close)
  d.row_factory=sqlite3.Row
  defaults.create(d)
 def test_parse(self):
  rows=feeds.parse_all(base64.b64encode((LINK+'\n'+LINK).encode()).decode())
  self.assertEqual(len(rows),1)
  self.assertEqual(rows[0]['type'],'xrayvless')
  with self.assertRaises(ValueError):feeds.parse_all(LINK+'\nunsupported://bad')
  with self.assertRaises(ValueError):feeds.parse_all(LINK.replace('type=ws','type=grpc'))
 def test_resolver(self):
  q=dict(op='resolver',direct='local',remote='https://1.1.1.1/dns-query')
  ws.change(self.db,{},q)
  self.assertEqual(ws.read()['resolver']['direct_dns'],'local')
  with self.assertRaises(ValueError):ws.change(self.db,{},dict(q,remote='http://invalid'))
  ws.change(self.db,{},dict(q,direct='',remote=''))
  self.assertFalse(ws.read()['resolver'])
 def test_url(self):
  for url in ('file:///test','http://example.org','https://user@example.org'):
   with self.assertRaises(ValueError):feeds.fetch(url)
 def test_refresh(self):
  url='https://example.org/sample'
  q=dict(op='addfeed',name='Test',url=url)
  with patch.object(feeds,'fetch',return_value=feeds.parse_all(LINK)):
   i=feeds.update(self.db,q)
   self.assertEqual(feeds.apply(self.db,ws.read()),0)
   self.assertNotIn(url.encode(),ws.file().read_bytes())
   self.assertNotIn(url,str(feeds.inventory(self.db,ws.read())))
   with self.assertRaises(ValueError):feeds.update(self.db,q)
  before=ws.file().read_bytes()
  with patch.object(feeds,'fetch',side_effect=TimeoutError()):
   with self.assertRaises(TimeoutError):feeds.update(self.db,dict(op='refreshfeed',id=i))
  self.assertEqual(before,ws.file().read_bytes())
  feeds.update(self.db,dict(op='resetfeed',id=i))
  self.assertFalse(ws.read()['feeds'])
 def test_collision(self):
  self.db.execute("update groups set url='https://example.org/sample'")
  with patch.object(feeds,'fetch',return_value=feeds.parse_all(LINK)):
   feeds.update(self.db,dict(op='refreshfeed',id=1))
  self.db.execute("update groups set url='https://example.org/changed'")
  self.assertEqual(feeds.apply(self.db,ws.read()),1)
  self.assertEqual(self.db.execute('select count(*) from profiles').fetchone()[0],0)
if __name__=='__main__':unittest.main()
