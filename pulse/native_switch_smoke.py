"""Exercise the real headless API against two local SOCKS peers and one failed peer."""
import json, http.client, socketserver, tempfile, threading
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

import bridge
import controller as ctl


class Peer(socketserver.StreamRequestHandler):
    def handle(self):
        self.connection.settimeout(4)
        hello=self.rfile.read(2)
        if not hello:return
        assert hello[0]==5
        self.rfile.read(hello[1])
        self.wfile.write(b'\x05\x00')
        cmd=self.rfile.read(4)
        if len(cmd)<4:return
        assert cmd[:2]==b'\x05\x01'
        size={1:4,4:16}.get(cmd[3])
        if cmd[3]==3:size=self.rfile.read(1)[0]
        self.rfile.read(size+2)
        self.wfile.write(b'\x05\x00\x00\x01\x7f\x00\x00\x01\x00\x00')
        if not self.rfile.readline(4096).startswith(b'GET '):return
        while self.rfile.readline(4096) not in (b'',b'\r\n'):pass
        self.wfile.write(b'HTTP/1.1 204 No Content\r\nConnection: close\r\nX-Peer: '+self.server.label+b'\r\n\r\n')


def through(session):
    conn=http.client.HTTPConnection('127.0.0.1',session.port,timeout=5)
    try:
        conn.request('GET','http://192.0.2.17/test')
        response=conn.getresponse()
        if response.status!=204 or response.getheader('X-Peer')!=str(session.i):
            raise RuntimeError('unexpected test peer')
    finally:conn.close()


def run(mode='local'):
    if mode!='local':
        import os
        assert os.environ.get('GITHUB_ACTIONS')=='true' or os.environ.get('USERNAME','').lower()=='wdagutilityaccount'
    print('Testing',mode,flush=True)
    with tempfile.TemporaryDirectory() as tmp:
        ctl.root=Path(tmp)
        ctl.prefs=ctl.root/'preferences.json'
        bridge.original=ctl.root/'absent'
        bridge.load()
        db=bridge.db
        db.execute("update route_profiles set raw_route=?", (json.dumps(dict(final=-1,rules=[])),))
        servers=[]
        for i in (1,2,3):
            peer=socketserver.ThreadingTCPServer(('127.0.0.1',0),Peer)
            peer.daemon_threads=True
            peer.label=str(i).encode()
            cfg=dict(type='socks',server='127.0.0.1',server_port=peer.server_address[1],version='5')
            if i==3:peer.server_close()
            else:
                servers.append(peer)
                threading.Thread(target=peer.serve_forever,daemon=True).start()
            db.execute("insert into profiles(id,gid,type,name,outbound_json) values(?,1,'socks',?,?)",(i,'test'+str(i),json.dumps(cfg)))
            bridge.rows[i]=dict(db.execute('select * from profiles where id=?',(i,)).fetchone())
        db.commit()
        vpn=SimpleNamespace(reserved=lambda:False)
        app=bridge.prepare_session(1,mode)
        try:
            app.start()
            pid,port=app.host.process.pid,app.port
            through(app)
            # Use local 204 responses tagged by the actual peer instead of an external HTTPS service.
            with patch.object(bridge,'verify_traffic',through):
                for target,expected in ((2,2),(1,1),(2,2),(3,2)):
                    app,result=bridge.switch_profile(app,app.i,target,vpn)
                    print('requested',target,'result',result,flush=True)
                    assert app and app.i==expected and app.port==port and app.host.process.pid==pid
                    assert result==('changed' if target==expected else 'restored')
                    through(app)
        finally:
            if app:app.close()
            for peer in servers:
                peer.shutdown()
                peer.server_close()
            db.close()
            ctl.store.close();ctl.store=None
        print('PASS native profile changes, traffic, rollback, same listener and process')


if __name__=='__main__':
    import sys
    for mode in sys.argv[1:] or ['local']:run(mode)
