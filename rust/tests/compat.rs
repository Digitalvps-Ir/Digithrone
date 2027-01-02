use digithrone::{policy::*, store::*, transport};
use rusqlite::Connection;
use serde_json::{Value, json};
use zeroize::Zeroizing;
fn fixture(w: Value) -> Zeroizing<Vec<u8>> {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(r#"
 create table groups(id integer,name text,url text);
 insert into groups values(1,'Group','');
 create table profiles(id integer,gid integer,name text,type text,test_country text,outbound_json text);
 insert into profiles values(2,1,'Test','vmess','','{}');
 create table route_profiles(id integer,name text,is_raw int,raw_route text);
 insert into route_profiles values(3,'Custom',1,'{"rules":[{"action":"sniff"},{"action":"route"}]}');
 create table settings(key text,value text);
 insert into settings values('test_concurrent','2');
 create table digithrone_ui(id integer,data text);
 "#).unwrap();
    db.execute(
        "insert into digithrone_ui values(1,?)",
        [json!({"workspace":w,"preferences":{"test_concurrent":"5"}}).to_string()],
    )
    .unwrap();
    let mut bytes = db.serialize("main").unwrap().to_vec();
    bytes[18..20].copy_from_slice(&[2, 2]);
    Zeroizing::new(bytes)
}
#[test]
fn storage_and_edits() {
    let snap = decode(fixture(json!({}))).unwrap();
    let fp = snap.profiles[&2].fingerprint();
    let snap=decode(fixture(json!({"profiles":{"2":{"source":fp,"row":null},"6":{"source":null,"row":{"gid":1,"type":"wireguard","name":"سلام","outbound_json":"{}"}}},"route":3}))).unwrap();
    assert!(!snap.profiles.contains_key(&2));
    assert_eq!(snap.profiles[&6].name, "سلام");
    assert_eq!(snap.settings["current_route_id"], "3");
    assert_eq!(snap.settings["test_concurrent"], "5");
    assert!(transport::config(&snap.profiles[&6]).is_err());
}
#[test]
fn deleted_profile_keeps_its_source_group_protected() {
    let source = decode(fixture(json!({}))).unwrap();
    assert!(source.edited_groups.is_empty());
    let fp = source.profiles[&2].fingerprint();
    let deleted = decode(fixture(json!({"profiles":{"2":{"source":fp,"row":null}}}))).unwrap();
    assert!(deleted.profiles.is_empty());
    assert_eq!(
        deleted.edited_groups.into_iter().collect::<Vec<_>>(),
        vec![1]
    );
}
#[test]
fn reject_corrupt_or_stale() {
    for w in [
        json!({"profiles":{"2":{"source":"wrong","row":null}}}),
        json!({"route":9}),
        json!({"rules":{"3":{"source":"bad","items":[]}}}),
        json!({"feeds":{"1":{"new":false,"signature":"bad"}}}),
    ] {
        assert!(decode(fixture(w)).is_err());
    }
    for n in [0, 16, 19, 100, 200] {
        assert!(decode(Zeroizing::new(vec![0; n])).is_err())
    }
}
#[test]
fn subscription_before_edits() {
    let snap=decode(fixture(json!({"feeds":{"7":{"new":true,"name":"Feed","rows":[{"id":99,"type":"vmess","gid":7,"name":"New","outbound_json":"{}"}]}}}))).unwrap();
    assert_eq!(snap.profiles[&99].group, 7);
    assert_eq!(snap.groups.len(), 2);
}
#[test]
fn routing_precedence() {
    use sha2::{Digest, Sha256};
    let fp = format!(
        "{:x}",
        Sha256::digest(br#"{"rules":[{"action":"sniff"},{"action":"route"}]}"#)
    );
    let snap = decode(fixture(
        json!({"rules":{"3":{"source":fp,"items":[{"action":"reject"}]}}}),
    ))
    .unwrap();
    assert_eq!(
        snap.routes[&3].raw.as_ref().unwrap()["rules"][1]["action"],
        "reject"
    );
}
#[test]
fn split_overlap_and_failover() {
    let paths = json!({"rules":[{"app":"C:/Game/Game.exe","interface":"Ethernet","interfaceId":"LAN","backup":"Wi-Fi","backupId":"wifi"}]});
    let mut s=decode(fixture(json!({"paths":paths,"split":{"split_tunnel_mode":"include","split_tunnel_apps":"[\"game.EXE\"]"}}))).unwrap();
    let nics = [
        Adapter {
            id: "WIFI",
            name: "New name",
        },
        Adapter {
            id: "unrelated",
            name: "Ethernet",
        },
    ];
    assert!(compile(&s, &nics).is_err());
    s.settings.insert(
        "split_tunnel_apps".into(),
        r#"["C:/Other/Game.exe"]"#.into(),
    );
    let plan = compile(&s, &nics).unwrap();
    assert!(plan.bindings[0].fallback);
    assert_eq!(plan.bindings[0].interface, "New name");
    assert!(compile(&s, &[]).is_err());
}
#[test]
fn wg_restricted_never_probes_public() {
    let mut v = json!({"address":["10.0.0.7/32"],"peers":[{"allowed_ips":["10.0.0.0/8"]}]});
    assert!(wg_targets(&v).unwrap().is_empty());
    v["digithrone_probe"] = json!("1.1.1.1:443");
    assert!(wg_targets(&v).is_err());
    v["digithrone_probe"] = json!("10.1.2.3:80");
    assert_eq!(wg_targets(&v).unwrap().len(), 1);
    v["peers"][0]["allowed_ips"] = json!(["0.0.0.0/0"]);
    v.as_object_mut().unwrap().remove("digithrone_probe");
    assert_eq!(wg_targets(&v).unwrap().len(), 2);
}
#[test]
fn packet_loss_is_not_zero_latency() {
    let q = quality(&[Some(10), Some(12), None, Some(100)]);
    assert_eq!(q.loss, Some(25.));
    assert_eq!(q.jitter, Some(2.));
    assert_eq!(quality(&[None]).ping, None);
    assert_eq!(quality(&[]).loss, None);
}
