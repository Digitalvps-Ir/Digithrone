"""Keep the first compatible classic snapshot in the Windows user's DPAPI vault."""
import sqlite3
from pathlib import Path
import os
import tempfile
import workspace as ws

def snapshot(source,destination):
    if destination.is_file():
        data=bytearray(ws.protect(destination.read_bytes(),True))
        if data[:16]!=b'SQLite format 3\x00':raise ValueError('invalid snapshot')
        # deserialize needs a standalone database with a rollback journal header.
        data[18:20]=b'\x01\x01'
        db=sqlite3.connect(':memory:')
        db.deserialize(bytes(data))
        return db
    if not source.is_file():return None
    db=sqlite3.connect(':memory:')
    src=sqlite3.connect(source.as_uri()+'?mode=ro',uri=True,timeout=5)
    try:src.backup(db)
    finally:src.close()
    if db.execute('pragma quick_check').fetchone()!=('ok',):raise ValueError('database')
    for table in ('profiles','settings','groups','route_profiles'):
        db.execute('select 1 from '+table+' limit 1')
    encrypted=ws.protect(db.serialize())
    with tempfile.NamedTemporaryFile(dir=destination.parent,delete=False) as f:
        f.write(encrypted)
        f.flush()
        os.fsync(f.fileno())
    try:
        os.rename(f.name,destination)
    except FileExistsError:
        db.close()
        return snapshot(source,destination)
    finally:Path(f.name).unlink(missing_ok=True)
    return db
