"""Single DPAPI-protected user store. The engine gets a disposable working copy."""
import json
import os
import sqlite3
import tempfile
from pathlib import Path
import workspace as ws
import subscriptions as feeds
import controller as ctl
import defaults


class MigrationConflict(ValueError):
    pass


def path():
    return ctl.root / "digithrone-v3.dpapi"


def check(db):
    if db.execute('pragma quick_check').fetchone()[0] != 'ok':
        raise MigrationConflict('integrity')
    for name in ('profiles','groups','route_profiles','settings'):
        db.execute('select 1 from '+name+' limit 1')


def unpack(data):
    buf=bytearray(ws.protect(data,True))
    if buf[:16]!=b'SQLite format 3\x00':raise MigrationConflict('invalid store')
    buf[18:20]=b'\x01\x01'
    db=sqlite3.connect(':memory:')
    db.deserialize(bytes(buf))
    db.row_factory=sqlite3.Row
    try:check(db)
    except Exception:
        db.close()
        raise
    return db


def overlay(db):
    row=db.execute('select data from digithrone_ui where id=1').fetchone()
    return json.loads(row[0])


def materialize(db,state,prefs):
    skipped=feeds.apply(db,state)
    source={r['id']:ws.fingerprint(r) for r in db.execute('select * from profiles')}
    skipped+=ws.apply(db,state)
    if skipped:raise MigrationConflict('stale changes')
    overrides={**state.get('resolver',{}),**state.get('split',{}),**state.get('expert',{})}
    overrides.update({k:v for k,v in prefs.items() if k in ctl.choices or k in ctl.limits or k in ctl.switches})
    db.executemany('insert or replace into settings(key,value) values (?,?)',overrides.items())
    return source


class Store:
    def __init__(self,original):
        self.base=None
        try:self.open(original)
        except Exception:
            self.close()
            raise

    def close(self):
        if self.base is not None:self.base.close()

    def open(self,original):
        self.dest=path()
        if self.dest.exists():
            self.base=unpack(self.dest.read_bytes())
            overlay(self.base)
            return
        legacy=ctl.root/'profiles-v1.dpapi'
        # Never create or change a legacy file. Preserve both inputs for rollback.
        if legacy.exists():
            self.base=base=unpack(legacy.read_bytes())
            if original.exists():
                old=sqlite3.connect(original.as_uri()+'?mode=ro',uri=True)
                try:
                    old.execute('begin')
                    check(old)
                    for table in ('profiles','groups','route_profiles','settings'):
                        query='select * from '+table+' order by 1'
                        if list(map(tuple,base.execute(query)))!=list(old.execute(query)):
                            raise MigrationConflict('divergent databases')
                finally:old.close()
        else:
            self.base=base=sqlite3.connect(':memory:')
            if original.exists():
                old=sqlite3.connect(original.as_uri()+'?mode=ro',uri=True)
                try:old.backup(base)
                finally:old.close()
            else:defaults.create(base)
        base.row_factory=sqlite3.Row
        check(base)
        self.base=base
        state=ws.read()
        prefs=json.loads(ctl.prefs.read_text()) if ctl.prefs.exists() else {}
        if not isinstance(state,dict) or not isinstance(prefs,dict):raise MigrationConflict('metadata')
        self.base.execute('create table digithrone_ui(id integer primary key check(id=1),data text not null)')
        self.base.commit()
        self.save(state,prefs)

    def data(self):
        return overlay(self.base)

    def working(self,state,prefs):
        db=sqlite3.connect(':memory:')
        db.row_factory=sqlite3.Row
        self.base.backup(db)
        try:
            with db:
                db.execute('drop table digithrone_ui')
                source=materialize(db,state,prefs)
            check(db)
            return db,source
        except Exception:
            db.close()
            raise

    def save(self,state,prefs):
        doc={'workspace':state,'preferences':prefs}
        test,_=self.working(state,prefs)
        test.close()
        # Publish only a fully round-tripped and validated database.
        staged=sqlite3.connect(':memory:')
        self.base.backup(staged)
        try:
            with staged:
                staged.execute('insert or replace into digithrone_ui values(1,?)',(json.dumps(doc),))
            blob=ws.protect(staged.serialize())
        finally:staged.close()
        verified=unpack(blob)
        try:
            if overlay(verified)!=doc:raise MigrationConflict('roundtrip')
            atomic_save(self.dest,blob)
        except Exception:
            verified.close()
            raise
        self.base.close()
        self.base=verified

    def set_state(self,state):
        self.save(state,self.data()['preferences'])

    def set_prefs(self,prefs):
        self.save(self.data()['workspace'],prefs)

    def checkpoint(self):
        atomic_save(self.dest.with_suffix('.restore'),self.dest.read_bytes())

    def restore(self):
        point=self.dest.with_suffix('.restore')
        blob=point.read_bytes()
        restored=unpack(blob)
        try:
            data=overlay(restored)
            db,_=self.working_from(restored,data)
            db.close()
            # Preserve the previous working state even if replacing the live file fails.
            atomic_save(self.dest.with_suffix('.before-restore'),self.dest.read_bytes())
            atomic_save(self.dest,blob)
        except Exception:
            restored.close()
            raise
        self.close()
        self.base=restored

    def working_from(self,base,data):
        old=self.base
        try:
            self.base=base
            return self.working(data['workspace'],data['preferences'])
        finally:self.base=old


def atomic_save(dest,blob):
    name=None
    try:
        with tempfile.NamedTemporaryFile(dir=dest.parent,delete=False) as f:
            name=Path(f.name)
            f.write(blob)
            f.flush()
            os.fsync(f.fileno())
        os.replace(name,dest)
    finally:
        if name:name.unlink(missing_ok=True)
