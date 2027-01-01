"""Ask the bundled native parser to validate a single profile in a fresh database."""
import json
import sqlite3
import shutil
import tempfile
from pathlib import Path
import defaults
import controller as ctl
import workspace as ws

types=('openvpn','ikev2','masque','masque-client')

def parse(text,install):
    if ctl.blocked():raise RuntimeError('conflict')
    if not isinstance(text,str) or not 1<=len(text)<=65536 or '\x00' in text:raise ValueError()
    with tempfile.TemporaryDirectory(dir=ctl.root,prefix='import-') as tmp:
        home=Path(tmp)
        for name in ('DigiThrone.exe','DigiThroneCore.exe','wintun.dll','zeltun.dll','libcronet.dll'):
            shutil.copyfile(install/name,home/name)
        (home/'config').mkdir()
        db=sqlite3.connect(home/'config/throne.db')
        try:
            defaults.create(db)
            with db:
                for key in ('url_scheme_auto_register','file_assoc_auto_register','windows_set_admin','core_dns_in_lan','startup'):
                    db.execute('insert or replace into settings(key,value) values(?,?)',(key,'false'))
            host=ctl.Desktop(home)
            try:
                host.start()
                host.api('POST','import',{'as':'profiles','group':1,'text':text,'wait':True})
            finally:
                if hasattr(host,'process') and host.process.poll() is None:
                    try:
                        host.api('POST','shutdown',{})
                        host.process.wait(timeout=15)
                    except Exception:
                        # This child only parses an isolated temporary database.
                        if host.process.poll() is None:
                            host.process.terminate()
                            host.process.wait(timeout=10)
                        raise
            result=db.execute('select type,name,outbound_json from profiles').fetchall()
            if len(result)!=1 or result[0][0] not in types:raise ValueError()
            kind,name,out=result[0]
            if not isinstance(json.loads(out),dict):raise ValueError()
            return dict(type=kind,name=name or kind,outbound_json=out)
        finally:db.close()

def add(q,db,source,install):
    group=int(q['group'])
    if not db.execute('select 1 from groups where id=?',(group,)).fetchone():raise ValueError()
    row=parse(q['text'].strip(),install)
    row['gid']=group
    state=ws.read()
    edits=state.setdefault('profiles',{})
    i=1+max([1000000,*source,*map(int,edits)])
    edits[str(i)]=dict(source=None,row=row)
    ws.write(state)
    return i
