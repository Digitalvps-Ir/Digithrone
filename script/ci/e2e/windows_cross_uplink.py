"""Check generated TUN bindings with two real Windows interfaces, without connecting."""

import argparse
import json
from pathlib import Path
import sqlite3
import subprocess
import tempfile


def seed(db):
    if db.execute("SELECT count(*) FROM profiles").fetchone()[0]:
        raise RuntimeError("Expected an empty test database")
    db.execute("INSERT OR IGNORE INTO groups(id,name) VALUES(0,'fixture')")
    fixtures = {
        "socks": {"type": "socks", "name": "fixture", "server": "203.0.113.8", "server_port": 1080},
        "xrayvless": {
            "protocol": "vless", "tag": "fixture2",
            "settings": {"address": "203.0.113.9", "port": 443,
                         "id": "00000000-0000-4000-8000-000000000001", "encryption": "none"},
        },
    }
    for kind, outbound in fixtures.items():
        db.execute("INSERT INTO profiles(type,name,gid,outbound_json) VALUES (?,?,0,?)",
                   (kind, kind, json.dumps(outbound)))


def check(document, vpn, app):
    if "missing-fixture" in (vpn, app):
        if "unavailable" not in str(document.get("error", "")).lower():
            raise RuntimeError("Missing adapter was not rejected")
        return "rejected"
    if document.get("error"):
        raise RuntimeError("Unexpected configuration error")
    outputs = document["singbox"]["outbounds"]
    direct = [o.get("bind_interface") for o in outputs if o.get("tag") == "digithrone-uplink-direct-0"]
    rules = [r for r in document["singbox"]["route"]["rules"]
             if r.get("outbound") == "digithrone-uplink-direct-0" and "curl.exe" in r.get("process_name", [])]
    if direct != ([app] if app else []) or len(rules) != int(bool(app)):
        raise RuntimeError("Wrong application path or process match")
    socks = [o.get("bind_interface") for o in outputs if o.get("server") == "203.0.113.8"]
    vless = [o.get("streamSettings", {}).get("sockopt", {}).get("interface")
             for o in (document.get("xray") or {}).get("outbounds", [])
             if o.get("protocol") == "vless" and o.get("settings", {}).get("address") == "203.0.113.9"]
    if socks + vless != [vpn or None]:
        raise RuntimeError("Wrong proxy path")
    return "socks" if socks else "vless"


def run(exe, data, first, second):
    # Copy the empty database created by discovery. The source stays read-only.
    source = sqlite3.connect((data / "config/throne.db").as_uri() + "?mode=ro", uri=True)
    try:
        with tempfile.TemporaryDirectory(prefix="DigiThrone paths ") as root:
            profile = Path(root) / "data"
            (profile / "config").mkdir(parents=True)
            db = sqlite3.connect(profile / "config/throne.db")
            try:
                if source.execute("SELECT count(*) FROM profiles").fetchone()[0]:
                    raise RuntimeError("Use only a fresh disposable database")
                source.backup(db)
                seed(db)
                pairs = [(first, second), (second, first), ("missing-fixture", first),
                         (second, "missing-fixture"), ("", "")]
                for i, (vpn, app) in enumerate(pairs):
                    rules = [json.dumps({"app": "curl.exe", "interface": app})] if app else []
                    db.executemany("INSERT OR REPLACE INTO settings(key,value) VALUES(?,?)",
                                   [("tun_engine", "sing-box"), ("vpn_uplink_interface", vpn),
                                    ("app_uplink_rules", json.dumps(rules))])
                    db.commit()
                    dump = Path(root) / str(i)
                    dump.mkdir()
                    subprocess.run([exe, "-dump-configs", dump, "-appdata", profile],
                                   capture_output=True, timeout=30, check=True)
                    results = sorted(check(json.loads(path.read_text(encoding="utf-8-sig")), vpn, app)
                                     for path in dump.glob("profile-*.tun.json"))
                    expected = ["rejected"] * 2 if i in (2, 3) else ["socks", "vless"]
                    if results != expected:
                        raise RuntimeError(f"Incomplete fixture results in case {i}")
            finally:
                db.close()
    finally:
        source.close()
    print("PASS: 10 generated TUN configurations, including reverse, missing and automatic paths")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("exe", type=Path)
    parser.add_argument("data", type=Path)
    parser.add_argument("first")
    parser.add_argument("second")
    args = parser.parse_args()
    if not args.first or not args.second or args.first.casefold() == args.second.casefold():
        parser.error("Specify two different active Windows interface names")
    run(args.exe.resolve(), args.data.resolve(), args.first, args.second)
