"""Opt-in live Windows test. Run with two adapter aliases from the pulse directory.

Sends HTTPS requests to Cloudflare using each interface, then verifies two
concurrent applications against the native engine in local mode. No host
TUN, system proxy or production profile is used. Exit addresses stay in memory.
"""
import argparse
import concurrent.futures
import http.client
import ipaddress
import json
import os
from pathlib import Path
import shutil
import socket
import sqlite3
import ssl
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "pulse"))
import bridge
import controller
import defaults
import native
import uplinks
import windows_cross_uplink as fixture

HOST = "www.cloudflare.com"
TRACE = "/cdn-cgi/trace"


def egress(body):
    for line in body.splitlines():
        if line.startswith(b"ip="):
            return ipaddress.ip_address(line[3:].decode())
    raise RuntimeError("Missing trace IP")


def baseline(route, destination):
    with socket.socket() as sock:
        sock.settimeout(8)
        uplinks.bind_socket(sock, route)
        sock.connect((destination, 443))
        assert sock.getsockname()[0] == route["ip"]
        with ssl.create_default_context().wrap_socket(sock, server_hostname=HOST) as tls:
            tls.sendall(f"GET {TRACE} HTTP/1.1\r\nHost: {HOST}\r\nConnection: close\r\n\r\n".encode())
            with http.client.HTTPResponse(tls) as response:
                response.begin()
                assert response.status == 200
                return egress(response.read(4096))


def request(exe, port, destination):
    cmd = [exe, "-q", "-4", "--noproxy", "", "--proxy", f"socks5://127.0.0.1:{port}",
           "--resolve", f"{HOST}:443:{destination}", "--max-time", "12", "-fsS", f"https://{HOST}{TRACE}"]
    result = subprocess.run(cmd, capture_output=True, timeout=17, check=True)
    return egress(result.stdout)


def generate(db, directory, names, workers):
    paths = [workers[0].name, str(workers[1])]
    q = dict(mode="include", apps="selected.exe", engine="sing-box", vpn="",
             rules=[dict(app=a, interface=n) for a, n in zip(paths, names)])
    settings, plan = uplinks.prepare(q, uplinks.inventory())
    session, _ = uplinks.compile_paths(settings, plan, uplinks.inventory())
    db.executemany("insert or replace into settings(key,value) values(?,?)", {**settings, **session}.items())
    db.commit()
    directory.mkdir()
    subprocess.run([bridge.install / "DigiThrone.exe", "-dump-configs", directory, "-appdata", directory.parent],
                   timeout=40, capture_output=True, check=True)
    f = next(directory.glob("profile-*.tun.json"))
    cfg = json.loads(f.read_text(encoding="utf-8-sig"))["singbox"]
    rules = [r for r in cfg["route"]["rules"] if any(
        a in r.get("process_name", []) + r.get("process_path", []) for a in paths)]
    outbounds = [o for o in cfg["outbounds"] if o["tag"] in {r["outbound"] for r in rules}]
    assert len(outbounds) == len(rules) == 2
    assert all(o["type"] == "direct" and o["bind_interface"] in names for o in outbounds)
    return rules, outbounds


def exercise(directory, workers, rules, outbounds, target, expected, pool):
    # Use only generated process rules and direct outbounds. Reject unmatched traffic.
    port = native.port((), udp=True)
    config = dict(inbounds=[dict(type="mixed", tag="mixed-in", listen="127.0.0.1", listen_port=port)],
                  outbounds=outbounds, route=dict(find_process=True, rules=rules + [dict(action="reject")]))
    bridge.db = db = sqlite3.connect(":memory:")
    defaults.create(db)
    obj = dict(type="custom", subtype="fullconfig", config=json.dumps(config), name="Lab")
    db.execute("insert into profiles(id,gid,type,name,outbound_json) values(1,1,'custom','Lab',?)", (json.dumps(obj),))
    db.execute("update groups set profiles_json='[1]' where id=1")
    db.commit()
    bridge.rows = {1: dict(type="custom")}
    bridge.settings = dict(db.execute("select key,value from settings"))
    bridge.settings["pulse_port"] = port
    session = bridge.Session(1)
    try:
        session.start()
        assert session.check_mode()
        for trial in range(2):
            results = list(pool.map(lambda exe: request(exe, port, target), workers))
            if results != expected:
                raise RuntimeError("Exit addresses changed or the per-process paths did not match")
            print("PASS", directory.name, "concurrent HTTPS round", trial + 1)
    finally:
        session.close()
        db.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("adapters", nargs=2)
    names = parser.parse_args().adapters
    nics = {n["name"]: n for n in uplinks.inventory()}
    if len(set(names)) != 2 or not set(names) <= set(nics):
        parser.error("Specify two distinct, active adapters")
    if controller.blocked():
        parser.error("An active client or proxy conflicts with the live test")
    routes = [next(r for r in nics[name]["routes"] if r["family"] == 4) for name in names]
    target = socket.getaddrinfo(HOST, 443, socket.AF_INET, socket.SOCK_STREAM)[0][4][0]
    with tempfile.TemporaryDirectory() as tmp, concurrent.futures.ThreadPoolExecutor(2) as pool:
        ips = list(pool.map(lambda r: baseline(r, target), routes))
        if ips[0] == ips[1]:
            raise RuntimeError("Inconclusive. Both adapters share a public IPv4 address")
        controller.root = home = Path(tmp)
        (home / "config").mkdir()
        workers = [home / "dtgame.exe", home / "dtvoice.exe"]
        for worker in workers:
            shutil.copyfile(Path(os.environ["SystemRoot"]) / "System32/curl.exe", worker)
        db = sqlite3.connect(home / "config/throne.db")
        try:
            defaults.create(db)
            fixture.seed(db)
            for idx, pair in enumerate((names, names[::-1])):
                folder = home / f"assignment-{idx + 1}"
                rules, outbounds = generate(db, folder, pair, workers)
                exercise(folder, workers, rules, outbounds, target, ips if idx == 0 else ips[::-1], pool)
        finally:
            db.close()


if __name__ == "__main__":
    main()
