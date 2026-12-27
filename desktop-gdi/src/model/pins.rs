//! The persisted format stays flat. The grouped view is derived, never saved.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

#[derive(Default, Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Pin {
    pub path: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_name: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Pin {
    pub fn new(path: String) -> Self {
        let name = stem(&path);
        Self {
            path,
            name,
            ..Self::default()
        }
    }
    pub fn target(&self) -> &str {
        self.extra
            .get("target")
            .and_then(Value::as_str)
            .filter(|v| !v.is_empty())
            .unwrap_or(&self.path)
    }
    pub fn key(&self) -> &str {
        self.group_id.as_deref().unwrap_or(&self.path)
    }
    fn ungroup(&mut self) {
        self.group_id = None;
        self.group_name = None;
    }
}
pub fn stem(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string()
}
fn valid_group(id: &str) -> bool {
    id.strip_prefix("group:")
        .is_some_and(|v| v.len() == 36 && v.bytes().all(|b| b == b'-' || b.is_ascii_hexdigit()))
}
fn groups(pins: Vec<Pin>) -> Vec<Vec<Pin>> {
    let mut groups: Vec<Vec<Pin>> = Vec::new();
    let mut by_id = HashMap::new();
    for mut pin in pins {
        if let Some(id) = pin.group_id.as_ref().filter(|s| valid_group(s)) {
            let idx = *by_id.entry(id.clone()).or_insert_with(|| {
                groups.push(Vec::new());
                groups.len() - 1
            });
            groups[idx].push(pin);
        } else {
            pin.ungroup();
            groups.push(vec![pin]);
        }
    }
    groups
}
pub fn normalize(pins: Vec<Pin>) -> Vec<Pin> {
    groups(pins)
        .into_iter()
        .flat_map(|mut row| {
            if row.len() == 1 {
                row[0].ungroup();
            }
            row
        })
        .collect()
}
pub fn edit(
    pins: &[Pin],
    action: &str,
    source: &str,
    target: &str,
    name: &str,
) -> Option<Vec<Pin>> {
    let mut rows = groups(pins.to_vec());
    let find = |key: &str| rows.iter().position(|r| r[0].key() == key);
    let to = find(target)?;
    match action {
        "move" | "combine" => {
            let from = find(source)?;
            if from == to {
                return None;
            }
            if action == "move" {
                let moving = rows.remove(from);
                rows.insert(to, moving);
            } else {
                if rows[from].len() != 1 {
                    return None;
                }
                let mut first = rows[from][0].clone();
                let id = match &rows[to][0].group_id {
                    Some(id) => id.clone(),
                    None => {
                        let id = unsafe { windows::Win32::System::Com::CoCreateGuid() }.ok()?;
                        format!("group:{id:?}").to_lowercase()
                    }
                };
                if !valid_group(&id) {
                    return None;
                }
                let name = rows[to][0]
                    .group_name
                    .clone()
                    .unwrap_or_else(|| "应用分组".into());
                first.ungroup();
                rows[to].push(first);
                for pin in &mut rows[to] {
                    pin.group_id = Some(id.clone());
                    pin.group_name = Some(name.clone());
                }
                rows.remove(from);
            }
        }
        _ if rows[to].len() < 2 => return None,
        "dissolve" => rows[to].iter_mut().for_each(Pin::ungroup),
        "rename" if !name.trim().is_empty() => {
            let label: String = name.trim().chars().take(32).collect();
            for p in &mut rows[to] {
                p.group_name = Some(label.clone());
            }
        }
        "extract" => {
            let i = rows[to].iter().position(|p| p.path == source)?;
            let mut pin = rows[to].remove(i);
            pin.ungroup();
            rows.insert(to + 1, vec![pin]);
        }
        _ => return None,
    }
    Some(normalize(rows.into_iter().flatten().collect()))
}

/// Apply one shell drop to the latest saved layout. A named destination
/// must still exist after the shell worker has finished resolving links.
pub fn dropped(
    current: &[Pin],
    incoming: Vec<Pin>,
    join: Option<&str>,
) -> Option<(Vec<Pin>, bool)> {
    let mut next = current.to_vec();
    let mut key = join.map(str::to_owned);
    if let Some(id) = &key {
        if !current.iter().any(|pin| pin.key() == id) {
            return None;
        }
    }
    let mut full = false;
    for item in incoming {
        let path = super::key(&item.path);
        let source = if let Some(existing) = next.iter().find(|p| super::key(&p.path) == path) {
            // Keep custom icons and launch arguments. Never silently move
            // a member out of a different folder or group an icon with itself.
            if key.is_none()
                || existing.group_id.is_some()
                || key.as_deref() == Some(existing.key())
            {
                continue;
            }
            existing.path.clone()
        } else {
            if next.len() >= super::PIN_LIMIT {
                full = true;
                continue;
            }
            let src = item.path.clone();
            next.push(item);
            src
        };
        if let Some(target) = &key {
            next = edit(&next, "combine", &source, target, "")?;
            key = Some(next.iter().find(|p| p.path == source)?.key().to_string());
        }
    }
    Some((next, full))
}

fn executable_key(path: &str) -> String {
    let path = path.to_lowercase();
    match path.strip_suffix("dingtalklauncher.exe") {
        Some(prefix) => format!("{prefix}dingtalk.exe"),
        None => path,
    }
}
fn ignored(path: &str) -> bool {
    matches!(
        path.rsplit('\\').next().unwrap_or_default(),
        "mydock.exe"
            | "dock_64.exe"
            | "dockmod64.exe"
            | "windowhost.exe"
            | "shellexperiencehost.exe"
            | "startmenuexperiencehost.exe"
            | "searchapp.exe"
            | "msedgewebview2.exe"
    )
}
/// Indexes contain only presentation fields. In particular no command arguments,
/// icon blobs or executable targets are sent to the browser.
pub fn present(pins: &[Pin], windows: &[Value], show_running: bool) -> Vec<Value> {
    let mut index = HashMap::new();
    let mut launchers: Vec<Value> = Vec::new();
    for pin in pins {
        index.insert(executable_key(pin.target()), launchers.len());
        let mut value = json!({"name":pin.name,"path":pin.path,"wins":[],"pinned":true});
        if pin
            .extra
            .get("icon")
            .and_then(Value::as_str)
            .is_some_and(|name| !name.is_empty())
        {
            value["customIcon"] = Value::Bool(true);
        }
        if let Some(ref group) = pin.group_id {
            value["groupId"] = json!(group);
            value["groupName"] = json!(pin.group_name.as_deref().unwrap_or("应用分组"));
        }
        launchers.push(value);
    }
    for w in windows {
        let Some(path) = w["path"].as_str().filter(|s| !s.is_empty()) else {
            continue;
        };
        let key = executable_key(path);
        if ignored(&key) || w["pid"] == std::process::id() {
            continue;
        }
        let i = if let Some(&i) = index.get(&key) {
            i
        } else if show_running && launchers.len() < pins.len() + 10 {
            let i = launchers.len();
            index.insert(key, i);
            launchers.push(json!({"name":stem(path),"path":path,"wins":[],"pinned":false}));
            i
        } else {
            continue;
        };
        launchers[i]["wins"]
            .as_array_mut()
            .unwrap()
            .push(json!({"hwnd":w["hwnd"],"title":w["title"]}));
    }
    let mut items: Vec<Value> = Vec::new();
    for item in launchers {
        if let Some(group) = item["groupId"].as_str() {
            if items.last().is_none_or(|last| last["path"] != group) {
                items.push(json!({"path":group,"name":item["groupName"],"pinned":true,"members":[],"wins":[]}));
            }
            let row = items.last_mut().unwrap();
            row["wins"]
                .as_array_mut()
                .unwrap()
                .extend(item["wins"].as_array().unwrap().iter().cloned());
            row["members"].as_array_mut().unwrap().push(item);
        } else {
            items.push(item);
        }
    }
    items
}
pub fn leaves(items: &[Value]) -> impl Iterator<Item = &Value> {
    items.iter().flat_map(|it| {
        it["members"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(std::slice::from_ref(it))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn desktop_drop_is_atomic_and_preserves_existing_icons() {
        let pin = |path: &str| Pin::new(path.to_string());
        let mut first = pin("a.lnk");
        first.extra.insert("icon".into(), json!("custom.png"));
        first.extra.insert("args".into(), json!(["--open"]));
        let original = vec![first.clone(), pin("b.exe")];
        let (same, _) = dropped(&original, vec![pin("A.LNK")], None).unwrap();
        assert_eq!(original, same);
        let (batch, full) = dropped(
            &original,
            vec![pin("A.LNK"), pin("c.url"), pin("d.exe")],
            Some("b.exe"),
        )
        .unwrap();
        assert!(!full);
        assert_eq!(batch.len(), 4);
        let group = batch[0].key();
        assert!(valid_group(group));
        assert!(batch.iter().all(|p| p.key() == group));
        assert_eq!(batch[1].extra, first.extra);
        let (more, _) = dropped(&batch, vec![pin("d.exe"), pin("e.lnk")], Some(group)).unwrap();
        assert_eq!(more.len(), 5);
        assert_eq!(more.last().unwrap().key(), group);
        assert!(dropped(&original, vec![pin("z.lnk")], Some(group)).is_none());
        assert_eq!(
            dropped(&original, vec![pin("a.lnk")], Some("a.lnk"))
                .unwrap()
                .0,
            original
        );
    }
    #[test]
    fn grouping_at_pin_limit_never_removes_or_duplicates_entries() {
        let pins: Vec<_> = (0..super::super::PIN_LIMIT)
            .map(|i| Pin::new(format!("{i}.exe")))
            .collect();
        let (next, full) = dropped(
            &pins,
            vec![Pin::new("new.lnk".into()), pins[1].clone()],
            Some("0.exe"),
        )
        .unwrap();
        assert!(full);
        assert_eq!(next.len(), pins.len());
        assert!(next[0].group_id.is_some());
        assert!(!next.iter().any(|p| p.path == "new.lnk"));
        let (unchanged, _) = dropped(&next, vec![pins[1].clone()], Some("2.exe")).unwrap();
        assert_eq!(unchanged, next);
    }
    #[test]
    fn custom_icon_flag_exposes_no_filename() {
        let mut p = Pin::new("browser.exe".into());
        p.extra.insert("icon".into(), json!("custom-user.png"));
        let visible = present(&[p], &[], true);
        assert_eq!(visible[0]["customIcon"], true);
        assert!(!visible[0].to_string().contains("custom-user.png"));
    }
    #[test]
    fn grouping_keeps_launch_data_and_memberships() {
        let mut pins: Vec<_> = ["a.exe", "b.exe", "c.exe"]
            .iter()
            .map(|n| Pin::new(n.to_string()))
            .collect();
        pins[0].extra.insert("args".into(), json!(["hello world"]));
        let mut merged = edit(&pins, "combine", "a.exe", "b.exe", "").unwrap();
        let g = merged[0].key().to_string();
        assert!(g.starts_with("group:"));
        merged = edit(&merged, "rename", "", &g, "  工作 ").unwrap();
        let items = present(
            &merged,
            &[json!({"path":"A.exe","hwnd":99,"title":"a"})],
            true,
        );
        assert_eq!(items[0]["name"], "工作");
        assert_eq!(items[0]["wins"][0]["hwnd"], 99);
        assert!(items[0]["members"][1].get("args").is_none());
        assert_eq!(leaves(&items).count(), 3);
        let split = edit(&merged, "extract", "b.exe", &g, "").unwrap();
        assert_eq!(split, pins);
        let shifted = edit(&merged, "move", &g, "c.exe", "").unwrap();
        assert_eq!(shifted[0].path, "c.exe");
        assert!(edit(&merged, "combine", &g, "c.exe", "").is_none());
    }
    #[test]
    fn windows_fold_into_shortcuts_and_running_list_is_bounded() {
        let pin: Pin = serde_json::from_value(
            json!({"path":"a.lnk","target":"DingTalkLauncher.exe","name":"钉钉"}),
        )
        .unwrap();
        let mut windows = vec![
            json!({"path":"dingtalk.exe","hwnd":"8"}),
            json!({"path":"WindowHost.exe","hwnd":"9"}),
        ];
        windows.extend((0..19).map(|i| json!({"path":format!("{i}.exe"),"hwnd":i})));
        let items = present(&[pin], &windows, true);
        assert_eq!(items[0]["wins"][0]["hwnd"], "8");
        assert_eq!(items.len(), 11);
        assert!(!items.iter().any(|v| v["path"] == "WindowHost.exe"));
    }
}
