from pathlib import Path
import json
import controller as ctl

def create(db):
    db.executescript(Path(__file__).with_name('schema.sql').read_text(encoding='utf-8'))
    db.execute("INSERT INTO groups(id,name) VALUES(1,'Local')")
    route={'final':-1,'rules':[{'action':'sniff'},{'action':'route','ip_is_private':True,'outbound':-2}]}
    db.execute("INSERT INTO route_profiles(id,name,is_raw,raw_route) VALUES(1,'Default',1,?)",(json.dumps(route),))
    settings=dict(current_group=1,current_route_id=1,test_concurrent=4,url_test_timeout_ms=6000,
        remote_dns='https://1.1.1.1/dns-query',direct_dns='local',use_dns_object='false',
        dns_final_out='remote',dns_cache_capacity=4096,enable_stats='true',traffic_graph_smooth='true',vpn_mtu=1500,
        vpn_strict_route='true',enable_tun_routing='true',dns_reverse_mapping='true',ui_animations='true',
        mux_concurrency=8,mux_max_connections=4,mux_min_streams=4,xray_mux_concurrency=8,
        xray_mux_max_connections=0,traffic_graph_seconds=60,ntp_server_port=123)
    for k in ctl.switches:settings.setdefault(k,'false')
    for k,v in ctl.choices.items():settings.setdefault(k,v[0])
    settings.update(log_level='info',xray_log_level='warning')
    db.executemany('insert into settings(key,value) values(?,?)',settings.items())
    db.commit()
