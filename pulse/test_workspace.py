import sqlite3,tempfile,unittest,json,base64
from pathlib import Path
import workspace as w

class TestWorkspace(unittest.TestCase):
 def setUp(self):
  tmp=tempfile.TemporaryDirectory()
  self.addCleanup(tmp.cleanup)
  self.addCleanup(setattr,w.ctl,'root',w.ctl.root)
  w.ctl.root=Path(tmp.name)
  self.db=d=sqlite3.connect(':memory:')
  self.addCleanup(d.close)
  d.row_factory=sqlite3.Row
  d.executescript("""
  create table profiles(id integer primary key,name,type,gid,outbound_json,latency,ip_out,test_country,service_checks);
  create table groups(id integer primary key,profiles_json);
  insert into groups values(1,'[1]'),(2,'[]');
  create table route_profiles(id integer primary key);
  insert into route_profiles values(1),(2);
  create table settings(key,value);
  insert into settings values('current_route_id','1');
  insert into profiles(id,name,type,gid,outbound_json) values(1,'Original','vmess',1,'{"server":"example.org","server_port":80}');
  """)
  self.source={1:w.fingerprint(self.row(1))}
  self.q=dict(id=1,op='edit',name='Test',group=2,host='example.com',port='443')
 def row(self,i):
  return self.db.execute('select * from profiles where id=?',(i,)).fetchone()
 def test_edit(self):
  w.change(self.db,self.source,self.q)
  self.assertNotIn(b'example.com',w.file().read_bytes())
  self.assertEqual(self.row(1)['name'],'Original')
  self.assertEqual(w.apply(self.db,w.read()),0)
  self.assertEqual(self.row(1)['name'],'Test')
  self.assertEqual([x[0] for x in self.db.execute('select profiles_json from groups order by id')],['[]','[1]'])
 def test_source_change(self):
  w.change(self.db,self.source,self.q)
  self.db.execute("update profiles set name='Updated'")
  self.assertEqual(w.apply(self.db,w.read()),1)
  self.assertEqual(self.row(1)['name'],'Updated')
 def test_copy(self):
  i=w.change(self.db,self.source,dict(self.q,op='copy'))
  w.apply(self.db,w.read())
  self.assertEqual(self.row(i)['name'],'Test')
  w.change(self.db,self.source,dict(id=i,op='remove'))
  self.assertFalse(w.read()['profiles'])
 def test_restore(self):
  w.change(self.db,self.source,dict(id=1,op='remove'))
  w.change(self.db,self.source,dict(id=1,op='restore'))
  w.apply(self.db,w.read())
  self.assertIsNotNone(self.row(1))
 def test_route(self):
  w.change(self.db,self.source,dict(id=2,op='route'))
  w.apply(self.db,w.read())
  self.assertEqual(self.db.execute('select value from settings').fetchone()[0],'2')
 def test_rule(self):
  self.db.executescript('''alter table route_profiles add column raw_route;alter table route_profiles add column is_raw;
  update route_profiles set is_raw=1,raw_route='{"rules":[{"action":"sniff"},{"action":"route"}]}' where id=2;''')
  q=dict(op='rule',field='ip_cidr',value='192.0.2.0/24',id=2,via='direct')
  w.change(self.db,self.source,q)
  with self.assertRaises(ValueError):w.change(self.db,self.source,q)
  w.apply(self.db,w.read())
  rules=json.loads(self.db.execute('select raw_route from route_profiles where id=2').fetchone()[0])['rules']
  self.assertEqual(rules[1]['outbound'],-2)
  w.change(self.db,self.source,dict(op='unrule',index=0,id=2))
  self.assertFalse(w.read()['rules'])
 def test_rule_types(self):
  self.db.executescript('''alter table route_profiles add column raw_route;alter table route_profiles add column is_raw;
  update route_profiles set is_raw=1,raw_route='{"rules":[]}' where id=2;''')
  for k,v in [('port','443'),('network','TCP'),('process_name','voice.exe'),('process_path',r'C:\Game\game.exe')]:
   w.change(self.db,self.source,dict(id=2,op='rule',field=k,value=v,via='direct'))
  for k,v in [('port','65536'),('network','HTTP'),('process_name','a.bat'),('process_path','game.exe')]:
   with self.assertRaises(ValueError):w.change(self.db,self.source,dict(id=2,op='rule',field=k,value=v,via='direct'))
  rules=w.read()['rules']['2']['items']
  self.assertEqual(rules[-1]['port'],[443])
  self.assertEqual(rules[-2]['network'],['tcp'])
 def test_wireguard(self):
  k=base64.b64encode(bytes(range(32))).decode()
  data=f'[Interface]\nPrivateKey={k}\nAddress=10.0.0.1/32\n[Peer]\nPublicKey={k}\nEndpoint=example.com:51820\nAllowedIPs=10.0.0.0/8'
  meta={}
  d=w.wireguard(data.replace('[Peer]','ListenPort=50001\nDNS=10.0.0.53, 10.0.0.54\n[Peer]'),meta)
  self.assertEqual(meta,dict(resolver='10.0.0.53'))
  self.assertEqual(d['peers'][0]['allowed_ips'],['10.0.0.0/8'])
  with self.assertRaises(ValueError):w.wireguard(data+'\nPostUp=invalid')
 def test_invalid(self):
  for key,val in [('host','x/dir'),('port',65536),('group',100),('name','')]:
   with self.assertRaises(ValueError):w.change(self.db,self.source,{**self.q,key:val})
  self.assertFalse(w.file().exists())
if __name__=='__main__':unittest.main()
