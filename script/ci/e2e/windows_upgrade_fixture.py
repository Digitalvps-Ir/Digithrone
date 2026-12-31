"""Seed and verify a disposable DigiThrone upgrade database in Windows CI."""
import argparse
import json
import sqlite3
from pathlib import Path

NAME = "Upgrade مسیر"
URL = "https://example.invalid/fixture"
OUTBOUND = {"type": "socks", "name": NAME, "server": "203.0.113.8", "server_port": 1080}
DOMAIN = ["service.example.invalid"]


# A remembered mode with automatic launch disabled must survive the upgrade
# without starting the synthetic proxy or requesting elevation.
MODES = {"remember_enable": "false", "tun_mode_enabled": "true",
         "system_proxy_enabled": "false", "remember_id": "72"}


def seed(db):
    if db.execute("SELECT COUNT(*) FROM profiles").fetchone()[0]:
        raise ValueError("Expected a fresh test database")
    db.execute("INSERT INTO settings(key,value) VALUES ('inbound_socks_port','19096') "
               "ON CONFLICT(key) DO UPDATE SET value=excluded.value")
    db.executemany("INSERT INTO settings(key,value) VALUES (?,?) "
                   "ON CONFLICT(key) DO UPDATE SET value=excluded.value", MODES.items())
    db.execute("INSERT INTO route_profiles(id,name,default_outbound_id) VALUES (71,?,-1)", (NAME,))
    db.execute("INSERT INTO route_rules(route_profile_id,rule_order,name,domain_json,outbound_id,action) "
               "VALUES (71,0,?,?,72,'route')", (NAME, json.dumps(DOMAIN)))
    db.execute("INSERT INTO groups(id,name,url,skip_auto_update,profiles_json,route_id) "
               "VALUES (73,?,?,1,'[72]',71)", (NAME, URL))
    db.execute("INSERT INTO groups_order(group_id,display_order) VALUES (73,73)")
    db.execute("INSERT INTO profiles(id,type,name,gid,outbound_json) VALUES (72,'socks',?,73,?)",
               (NAME, json.dumps(OUTBOUND)))
    db.execute("UPDATE entity_ids SET profile_last_id=72,group_last_id=73,route_profile_last_id=71")


def verify(db):
    if db.execute("PRAGMA integrity_check").fetchall() != [("ok",)]:
        raise ValueError("Upgrade failed SQLite integrity check")
    if db.execute("SELECT value FROM settings WHERE key='inbound_socks_port'").fetchone() != ("19096",):
        raise ValueError("Upgrade lost the saved listener")
    saved = dict(db.execute("SELECT key,value FROM settings"))
    for key, value in MODES.items():
        if saved.get(key) != value:
            raise ValueError(f"Upgrade changed saved mode or profile selection: {key}")
    rows = db.execute("""
        SELECT g.name,g.url,g.profiles_json,p.name,p.outbound_json,r.name,q.domain_json,q.action
        FROM groups g JOIN groups_order o ON o.group_id=g.id
        JOIN profiles p ON p.gid=g.id AND p.type='socks'
        JOIN route_profiles r ON r.id=g.route_id
        JOIN route_rules q ON q.route_profile_id=r.id AND q.outbound_id=p.id
        WHERE g.id=73 AND p.id=72 AND r.id=71 AND q.disabled=0
    """).fetchall()
    if len(rows) != 1:
        raise ValueError("Upgrade lost or duplicated a linked profile, subscription or rule")
    group, url, ids, profile, outbound, route, domains, action = rows[0]
    if (group, url, json.loads(ids), profile, route, json.loads(domains), action) != (
            NAME, URL, [72], NAME, NAME, DOMAIN, "route"):
        raise ValueError("Upgrade changed subscription or route data")
    actual = json.loads(outbound)
    if any(actual.get(k) != OUTBOUND[k] for k in ("type", "server", "server_port")):
        raise ValueError("Upgrade changed the proxy endpoint")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["seed", "verify"])
    parser.add_argument("database", type=Path)
    args = parser.parse_args()
    mode = "rw" if args.action == "seed" else "ro"
    with sqlite3.connect(args.database.resolve().as_uri() + "?mode=" + mode, uri=True) as db:
        if args.action == "seed":
            seed(db)
        verify(db)

