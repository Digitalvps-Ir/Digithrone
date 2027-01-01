"""Run only on disposable Windows workers. A fresh WireGuard peer per mode."""
import http.client
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path
import bridge as b
import controller as ctl
import workspace as ws

def through(port=None, dst="192.0.2.17"):
    c=http.client.HTTPConnection("127.0.0.1" if port else dst,port or 8080,timeout=6)
    try:
        c.request("GET",f"http://{dst}:8080/test" if port else "/test")
        resp=c.getresponse()
        return resp.status==204 and resp.getheader("X-Verified-Peer")=="wg-fixture"
    except (OSError,http.client.HTTPException):
        return False
    finally:
        c.close()

def run(mode):
    assert os.environ.get("GITHUB_ACTIONS")=="true" or os.environ.get("USERNAME","").lower()=="wdagutilityaccount"
    with tempfile.TemporaryDirectory() as tmp:
        ctl.root=Path(tmp)
        ctl.prefs=ctl.root/"preferences.json"
        b.original=ctl.root/"absent"
        b.load()
        app=None
        peer=subprocess.Popen([sys.argv[1],"--pipe"],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True)
        try:
            client,public=peer.stdout.readline().split()
            conf=f"""[Interface]
Address=192.0.2.10/32
MTU=1380
PrivateKey={client}
[Peer]
Endpoint=127.0.0.1:51848
PublicKey={public}
AllowedIPs=192.0.2.17/32
"""
            i=ws.change(b.db,b.source,dict(probe="192.0.2.17:8080",op="new",kind="wireguard",config=conf,group=1,name="Fixture"))
            b.load()
            with b.db:
                b.db.execute("update route_profiles set raw_route=?",(json.dumps(dict(final=-1,rules=[])),))
                if mode in ("include","exclude"):
                    values=[("split_tunnel_mode",mode),("split_tunnel_apps",json.dumps([Path(sys.executable).name]))]
                    b.db.executemany("insert or replace into settings(key,value) values (?,?)",values)
                    b.settings.update(values)
            app=b.prepare_session(i,mode if mode in ("local","system") else "tun")
            b.start_verified(app)
            assert app.check_mode()
            assert through(app.port)==(mode!="exclude"),"unexpected process path"
            if mode in ("include","exclude","tun"):
                assert through()==(mode!="exclude"),"TUN capture mismatch"
            assert not through(app.port,"198.51.100.17"),"outside AllowedIPs reached peer"
            if mode=="local":
                peer.stdin.close()
                peer.wait(8)
                until=time.monotonic()+26
                while time.monotonic()<until and app.health.sample()!=-1:
                    time.sleep(.3)
                assert app.health.sample()==-1,"dead peer reported as healthy"
            print("PASS WireGuard",mode,flush=True)
        finally:
            if app:app.close()
            peer.stdin.close()
            peer.wait(8)
            b.db.close()
            ctl.store.close()
            ctl.store=None
        assert not list(ctl.root.glob("session-*"))

if __name__=="__main__":
    for case in ("local","system","tun","include","exclude"):
        run(case)
