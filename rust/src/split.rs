//! Local Split Apps overlay. Use the same rule compiler for local and TUN flows.
use crate::{
    policy,
    store::{Result, Snapshot},
};
use serde_json::{Value, json};
const BAD: &str = "Invalid Split Apps settings";
#[derive(Clone, PartialEq, Debug)]
pub struct Rules {
    pub mode: String,
    pub list: Vec<String>,
    pub paths: Value,
}
impl Rules {
    pub fn from_snapshot(s: &Snapshot) -> Result<Self> {
        let paths = policy::paths(s)?;
        if !paths["rules"].is_array() {
            return Err(BAD);
        }
        let mode = s
            .settings
            .get("split_tunnel_mode")
            .cloned()
            .unwrap_or_else(|| "off".into());
        let list = match s.settings.get("split_tunnel_apps").map(String::as_str) {
            None | Some("") => vec![],
            Some(raw) => serde_json::from_str(raw).map_err(|_| BAD)?,
        };
        Ok(Self { mode, list, paths })
    }
    pub fn overlay(&self, s: &mut Snapshot) -> Result<()> {
        if !s.workspace.is_object()
            || !self.paths["rules"].is_array()
            || !matches!(self.mode.as_str(), "" | "include" | "exclude" | "off")
        {
            return Err(BAD);
        }
        s.settings
            .insert("split_tunnel_mode".into(), self.mode.clone());
        s.settings.insert(
            "split_tunnel_apps".into(),
            serde_json::to_string(&self.list).map_err(|_| BAD)?,
        );
        s.workspace["paths"] = self.paths.clone();
        Ok(())
    }
    pub fn items(&self) -> Vec<(String, String)> {
        let mut items = self
            .list
            .iter()
            .map(|exe| {
                (
                    exe.clone(),
                    match self.mode.as_str() {
                        "include" => "فقط از پروکسی",
                        "exclude" => "مستقیم",
                        _ => "غیرفعال",
                    }
                    .into(),
                )
            })
            .collect::<Vec<_>>();
        if let Some(paths) = self.paths["rules"].as_array() {
            for row in paths {
                let target = if row["enabled"] == false {
                    "غیرفعال"
                } else {
                    row["interface"].as_str().unwrap_or("—")
                };
                items.push((row["app"].as_str().unwrap_or("—").into(), target.into()))
            }
        }
        items
    }
    pub fn add(&mut self, app: &str, mode: &str, nic: Option<(&str, &str)>) -> Result<()> {
        if let Some((alias, guid)) = nic {
            if alias.is_empty() || guid.is_empty() {
                return Err(BAD);
            }
            self.paths["rules"]
                .as_array_mut()
                .ok_or(BAD)?
                .push(json!({"app":app,"interface":alias,"interfaceId":guid,"enabled":true}));
        } else {
            if !matches!(mode, "include" | "exclude")
                || (!self.list.is_empty() && mode != self.mode)
            {
                return Err("Use a single Split mode");
            }
            if self.list.iter().any(|a| a.eq_ignore_ascii_case(app)) {
                return Err("Duplicate program");
            }
            self.mode = mode.into();
            self.list.push(app.into());
        }
        Ok(())
    }
    pub fn remove(&mut self, index: usize) -> Result<()> {
        if index < self.list.len() {
            self.list.remove(index);
            if self.list.is_empty() {
                self.mode = "off".into()
            }
        } else {
            let i = index - self.list.len();
            let paths = self.paths["rules"].as_array_mut().ok_or(BAD)?;
            if i >= paths.len() {
                return Err(BAD);
            }
            paths.remove(i);
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edit_split_without_changing_vpn() {
        let mut r = Rules {
            mode: "off".into(),
            list: vec![],
            paths: json!({"vpn":"LAN","rules":[]}),
        };
        r.add("Game.exe", "include", None).unwrap();
        assert!(r.add("game.EXE", "include", None).is_err());
        assert!(r.add("second.exe", "exclude", None).is_err());
        r.add("voice.exe", "", Some(("Wi-Fi", "guid"))).unwrap();
        assert_eq!(r.items().len(), 2);
        r.remove(0).unwrap();
        assert_eq!(r.mode, "off");
        assert_eq!(r.paths["rules"][0]["interfaceId"], "guid");
        r.remove(0).unwrap();
        assert_eq!(r.paths["vpn"], "LAN");
        assert!(r.remove(0).is_err());
    }
}
