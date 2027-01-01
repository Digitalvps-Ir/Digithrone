"""Isolated native core connectivity check. Never changes system routing."""
import http.client
import http.server
import json
from pathlib import Path
import tempfile
import threading

import bridge
import controller as ctl


class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(204)
        self.end_headers()

    def log_message(self,*args):
        pass


def run():
    with tempfile.TemporaryDirectory() as tmp:
        ctl.root=Path(tmp)
        ctl.prefs=ctl.root/'preferences.json'
        bridge.original=ctl.root/'absent'
        bridge.load()
        db=bridge.db
        cfg=dict(type='socks',server='127.0.0.1',server_port=9,version='5')
        db.execute("insert into profiles(id,gid,type,name,outbound_json) values(1,1,'socks','test',?)",(json.dumps(cfg),))
        db.commit()
        bridge.rows[1]=dict(db.execute('select * from profiles').fetchone())
        app=bridge.Session(1)
        try:
            app.start()
            status=app.host.api('GET','status')
            assert status['state']=='running' and not status['tun'] and not status['system_proxy']
            with http.server.HTTPServer(('127.0.0.1',0),Handler) as srv:
                srv.timeout=6
                t=threading.Thread(target=srv.handle_request,daemon=True)
                t.start()
                c=http.client.HTTPConnection('127.0.0.1',app.port,timeout=5)
                try:
                    c.request('GET','http://127.0.0.1:%d/'%srv.server_port)
                    assert c.getresponse().status==204
                finally:c.close()
                t.join(timeout=7)
                assert not t.is_alive()
            assert len(app.rates())==2
        finally:app.close()
        assert not list(ctl.root.glob('session-*'))
        db.close()
        ctl.store.close()
        print('PASS: native backend, local HTTP forwarding, stats, shutdown and cleanup')


if __name__=='__main__':run()
