import json
import sqlite3
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
import controller as ctl
import workspace as ws
import unified,defaults


class UnifiedTests(unittest.TestCase):
    def setUp(self):
        temp=tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root=Path(temp.name)
        for key,value in [('root',self.root),('prefs',self.root/'preferences.json'),('store',None)]:
            ctx=patch.object(ctl,key,value)
            ctx.start()
            self.addCleanup(ctx.stop)
        self.addCleanup(lambda:ctl.store and ctl.store.close())
        self.src=self.root/'throne.db'
        db=sqlite3.connect(self.src)
        defaults.create(db)
        db.execute("insert into profiles(id,gid,type,name,outbound_json) values(1,1,'wireguard','test','{}')")
        db.commit()
        self.old=self.root/'profiles-v1.dpapi'
        self.old.write_bytes(ws.protect(db.serialize()))
        db.close()

    def test_migrate(self):
        ctl.prefs.write_text(json.dumps(dict(wg_1='true',vpn_mtu='1350')))
        ws.write(dict(wgResolvers={'1':'windows'},listener=20808))
        original=[p.read_bytes() for p in (self.src,self.old,ctl.prefs,ws.file())]
        ctl.store=unified.Store(self.src)
        self.assertEqual(ws.read()['wgResolvers'],{'1':'windows'})
        ctl.save('vpn_mtu','1400')
        ws.write(dict(ws.read(),listener=10808))
        ctl.store.close()
        ctl.store=unified.Store(self.src)
        db,_=ctl.store.working(ws.read(),ctl.read())
        self.assertEqual(db.execute("select value from settings where key='vpn_mtu'").fetchone()[0],'1400')
        self.assertEqual(ws.read()['listener'],10808)
        self.assertEqual(ctl.read()['wg_1'],'true')
        self.assertEqual(original,[p.read_bytes() for p in (self.src,self.old,ctl.prefs,ws.file())])
        self.assertFalse(unified.path().read_bytes().startswith(b'SQLite'))
        db.close()

    def test_conflict(self):
        db=sqlite3.connect(self.src)
        db.execute("update profiles set name='drift'")
        db.commit()
        db.close()
        with self.assertRaises(unified.MigrationConflict):unified.Store(self.src)
        self.assertFalse(unified.path().exists())

    def test_failed_save(self):
        ctl.store=unified.Store(self.src)
        before=unified.path().read_bytes()
        with patch('unified.os.replace',side_effect=OSError):
            with self.assertRaises(OSError):ws.write({'listener':12345})
        self.assertEqual(before,unified.path().read_bytes())
        self.assertEqual(ws.read(),{})

    def test_stale_edits(self):
        ws.write(dict(profiles={'1':dict(source='conflict',row=None)}))
        with self.assertRaises(unified.MigrationConflict):unified.Store(self.src)
        self.assertFalse(unified.path().exists())

    def test_recovery(self):
        ctl.store=unified.Store(self.src)
        ws.write({'listener':10808})
        ctl.store.checkpoint()
        ws.write({'listener':20808})
        ctl.store.restore()
        self.assertEqual(ws.read()['listener'],10808)
        before=unified.path().read_bytes()
        unified.path().with_suffix('.restore').write_bytes(b'damaged')
        with self.assertRaises((OSError,ValueError)):ctl.store.restore()
        self.assertEqual(unified.path().read_bytes(),before)
