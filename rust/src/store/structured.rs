//! Translate the persisted Stable route schema without executing database text.
//! An unsupported active predicate invalidates the entire policy, never just one rule.
use super::{Connection, V, json};
use rusqlite::types::ValueRef;

pub(super) fn translate(db: &Connection, id: i64) -> Option<V> {
    let (outbound, custom, endpoints, hops) = db.query_row(
        "SELECT default_outbound_id,custom_dns,endpoint_profile_ids,inner_hop_endpoint_ids FROM route_profiles WHERE id=?",
        [id],|row|Ok((row.get::<_,i64>(0)?,row.get::<_,i64>(1)?,row.get::<_,String>(2)?,row.get::<_,String>(3)?))
    ).ok()?;
    if custom != 0
        || !matches!(outbound, -1 | -2)
        || [&endpoints, &hops]
            .into_iter()
            .any(|v| serde_json::from_str::<V>(v).ok() != Some(json!([])))
    {
        return None;
    }
    let mut query = db
        .prepare("SELECT * FROM route_rules WHERE route_profile_id=? ORDER BY rule_order")
        .ok()?;
    let fields = query
        .column_names()
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let mut rows = query.query([id]).ok()?;
    let mut rules = Vec::new();
    while let Some(row) = rows.next().ok()? {
        let kind = row.get::<_, i64>("type").ok()?;
        if kind == 13 {
            return None;
        }
        match row.get::<_, i64>("disabled").ok()? {
            1 => continue,
            0 => (),
            _ => return None,
        }
        let action = row.get::<_, String>("action").ok()?;
        let target = row.get::<_, i64>("outbound_id").ok()?;
        match (kind, action.as_str(), target) {
            (0, "route", -1 | -2)
            | (0, "reject", _)
            | (1, "route", -1)
            | (2, "route", -2)
            | (3, "reject", _) => (),
            _ => return None,
        }
        let mut rule = json!({"action":action});
        if action == "route" {
            rule["outbound"] = json!(target);
        }
        for (i, key) in fields.iter().enumerate() {
            if matches!(
                key.as_str(),
                "name"
                    | "type"
                    | "disabled"
                    | "outbound_id"
                    | "action"
                    | "route_profile_id"
                    | "rule_order"
            ) {
                continue;
            }
            let value = match row.get_ref(i).ok()? {
                ValueRef::Null | ValueRef::Text(b"") => continue,
                ValueRef::Integer(0) if !key.ends_with("_json") => continue,
                ValueRef::Integer(1) if matches!(key.as_str(), "invert" | "ip_is_private") => {
                    V::Bool(true)
                }
                ValueRef::Text(t) if key.ends_with("_json") => {
                    let v = serde_json::from_slice::<V>(t).ok()?;
                    if v.as_array()?.is_empty() {
                        continue;
                    }
                    v
                }
                ValueRef::Text(t) if key == "network" => {
                    V::String(std::str::from_utf8(t).ok()?.into())
                }
                ValueRef::Text(b"4") if key == "ip_version" => json!(4),
                ValueRef::Text(b"6") if key == "ip_version" => json!(6),
                _ => return None,
            };
            let name = key.strip_suffix("_json").unwrap_or(key);
            if !matches!(
                name,
                "domain"
                    | "domain_suffix"
                    | "domain_keyword"
                    | "network"
                    | "invert"
                    | "ip_version"
                    | "ip_cidr"
                    | "ip_is_private"
                    | "port"
                    | "port_range"
            ) {
                return None;
            }
            rule[name] = value;
        }
        rules.push(rule);
    }
    Some(json!({"final":outbound,"rules":rules}))
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::routing::{PathChoice::*, Router};
    use std::path::Path;
    fn fixture() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(r#"
            CREATE TABLE route_profiles(id,default_outbound_id,custom_dns,endpoint_profile_ids,inner_hop_endpoint_ids);
            INSERT INTO route_profiles VALUES(4,-1,0,'[]','[]');
            CREATE TABLE route_rules(route_profile_id,rule_order,type,disabled,action,outbound_id,network,port_json,domain_json,ip_is_private,invert,process_name_json);
            INSERT INTO route_rules VALUES(4,4,0,0,'route',-2,'','[]','["a.test"]',1,0,'[]'),
              (4,1,0,0,'reject',-2,'udp','["53"]','[]',0,0,'[]'),
              (4,0,4,1,'route',-2,'','[]','[]',0,0,'["game.exe"]');
        "#).unwrap();
        db
    }
    #[test]
    fn stable_rules_keep_priority_and_transport() {
        let db = fixture();
        let data = translate(&db, 4).unwrap();
        assert_eq!(data["rules"].as_array().unwrap().len(), 2);
        let r = Router::load(&data, Path::new(".")).unwrap();
        let a = "192.168.10.1:53".parse().unwrap();
        assert_eq!(r.decide_udp(&a), Block);
        assert_eq!(r.decide(&a), Direct);
        assert_eq!(r.decide(&"a.test:80".parse().unwrap()), Direct);
        assert_eq!(r.decide(&"other.test:80".parse().unwrap()), Proxy);
    }
    #[test]
    fn incompatible_structured_policy_never_drops_active_constraints() {
        for sql in [
            "UPDATE route_profiles SET custom_dns=1",
            "UPDATE route_profiles SET inner_hop_endpoint_ids='[1]'",
            "UPDATE route_profiles SET default_outbound_id=55",
            "UPDATE route_rules SET disabled=0",
            "UPDATE route_rules SET process_name_json='[1]'",
            "UPDATE route_rules SET domain_json='broken'",
            "UPDATE route_rules SET type=13",
            "UPDATE route_rules SET action='unknown'",
        ] {
            let db = fixture();
            db.execute_batch(sql).unwrap();
            assert!(translate(&db, 4).is_none());
        }
    }
}
