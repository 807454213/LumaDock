//! Drag payloads only originate at the native OLE file drop boundary.
//! Preserve the original paths and order when validating a drag, including
//! when a slow network path misses the gesture's deadline.
use super::*;
use crate::platform::shell::{self, Pick};
use std::{
    path::Path,
    sync::{Arc, Mutex},
};

pub(super) fn accessible(paths: Vec<String>, folders: bool, limit: Duration) -> Vec<String> {
    let deadline = Instant::now() + limit;
    let mut checked = vec![None; paths.len()];
    let workers = paths.len().min(8);
    let queue = Arc::new(Mutex::new(paths.into_iter().enumerate()));
    let (tx, rx) = mpsc::channel();
    for _ in 0..workers {
        let q = queue.clone();
        let sender = tx.clone();
        thread::spawn(move || {
            while Instant::now() < deadline {
                let Some((i, p)) = q.lock().unwrap().next() else {
                    break;
                };
                if Path::new(&p)
                    .metadata()
                    .is_ok_and(|m| !folders || m.is_dir())
                    && sender.send((i, p)).is_err()
                {
                    break;
                }
            }
        });
    }
    drop(tx);
    while let Ok((i, p)) = rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        checked[i] = Some(p);
    }
    checked.into_iter().flatten().collect()
}
fn merge_shelf(before: &[String], files: &[String]) -> (Vec<String>, bool) {
    let mut next = model::merge(before, files, model::SHELF_LIMIT + 1);
    let overflow = next.len() > model::SHELF_LIMIT;
    next.truncate(model::SHELF_LIMIT);
    (next, overflow)
}
impl App {
    fn save_folders(&mut self, paths: Vec<String>) -> Value {
        match self.store.set(|c| c.folder_paths = paths) {
            Ok(true) => {
                self.position_panel();
                self.mark(Role::Quick);
                json!({})
            }
            Ok(false) => json!({}),
            Err(e) => {
                self.log(e);
                json!({"message":"文件夹列表保存失败。"})
            }
        }
    }
    fn folder_add(&mut self, files: Vec<String>, drop: bool) -> Value {
        let next = model::merge(&self.store.folder_paths, &files, usize::MAX);
        let n = next.len().saturating_sub(self.store.folder_paths.len());
        if n == 0 {
            return json!({"message":"所选文件夹已在列表中。"});
        }
        let result = self.save_folders(next);
        if result["message"].is_string() {
            return result;
        }
        if drop {
            json!({"added":n,"message":format!("已收藏 {n} 个文件夹")})
        } else {
            json!({"added":n})
        }
    }
    pub(super) fn drop_folders(&mut self, req: Reply, files: Vec<String>) {
        if req.source.role == Role::Quick && !self.begin_folder_drop() {
            self.reply(req, false);
            return;
        }
        self.worker(
            move || {
                accessible(
                    model::merge(&[], &files, 1024),
                    true,
                    Duration::from_secs(10),
                )
            },
            move |app, folders| {
                app.end_folder_drop(req.frame);
                if app.closing {
                    return;
                }
                let result = if folders.is_empty() {
                    json!({"message":"请拖入可访问的文件夹。"})
                } else {
                    app.folder_add(folders, true)
                };
                app.reply(req, result);
            },
        );
    }
    pub(super) fn folders(&mut self, req: Reply, v: &Value) -> Result<()> {
        let path = string(&v["path"]);
        let mut result = json!({});
        match string(&v["action"]) {
            "add" => {
                let folders = self.pick("添加常用文件夹", Pick::Folders)?;
                if !folders.is_empty() {
                    result = self.folder_add(folders, false);
                }
            }
            "remove" => {
                result = self.save_folders(
                    self.store
                        .folder_paths
                        .iter()
                        .filter(|p| *p != path)
                        .cloned()
                        .collect(),
                )
            }
            "open" if self.store.folder_paths.iter().any(|p| p == path) => {
                let p = path.to_owned();
                let test = self.intercept("folder:open");
                self.worker(move||Path::new(&p).is_dir()&&(test||shell::launch(&p,&[])),move|app,ok|{
                    app.reply(req,if ok{json!({})}else{json!({"message":"无法打开该文件夹，请检查路径、访问权限或网络连接。"})});
                    if ok&&app.live(req){app.close_panel();}
                });
                return Ok(());
            }
            _ => {}
        }
        self.reply(req, result);
        Ok(())
    }
    pub(super) fn save_shelf(&mut self, next: Vec<String>) -> Value {
        if next == self.store.shelf_paths {
            return Value::Null;
        }
        let now = epoch_ms();
        let mut times = self
            .store
            .extra
            .get("shelfTimes")
            .cloned()
            .unwrap_or_default();
        if !times.is_object() {
            times = json!({});
        }
        times
            .as_object_mut()
            .unwrap()
            .retain(|p, _| next.contains(p));
        if self.store.num("shelfTTL") > 0. {
            for p in &next {
                if !times[p].is_number() {
                    times[p] = json!(now);
                }
            }
        }
        match self.store.set(|c| {
            c.shelf_paths = next;
            if !times.as_object().unwrap().is_empty() {
                c.extra.insert("shelfTimes".to_string(), times);
            } else {
                c.extra.remove("shelfTimes");
            }
        }) {
            Ok(_) => {
                self.mark(Role::Quick);
                self.mark(Role::Finder);
                if self.store.num("shelfTTL") > 1. {
                    self.schedule(Timer::ExpireShelf, 1000);
                }
                Value::Null
            }
            Err(e) => {
                self.log(e);
                json!("暂存架保存失败。")
            }
        }
    }
    pub(super) fn shelf_add(&mut self, paths: Vec<String>) -> Value {
        if paths.is_empty() {
            return Value::Null;
        }
        let (next, overflow) = merge_shelf(&self.store.shelf_paths, &paths);
        let err = self.save_shelf(next);
        if overflow && err.is_null() {
            json!("暂存架最多容纳 200 项，超出部分未添加。")
        } else {
            err
        }
    }
    pub(super) fn shelf(&mut self, req: Reply, v: &Value) -> Result<()> {
        let path = string(&v["value"]);
        let action = string(&v["action"]);
        let result = match action {
            "clear" => {
                let before = self.store.shelf_paths.clone();
                let result = self.save_shelf(vec![]);
                if result.is_null() && !before.is_empty() {
                    self.shelf.undo = before;
                    json!("已清空，可在「整理」中撤销")
                } else {
                    result
                }
            }
            "remove" => self.save_shelf(
                self.store
                    .shelf_paths
                    .iter()
                    .filter(|p| *p != path)
                    .cloned()
                    .collect(),
            ),
            "add" | "folder" => {
                let paths = self.pick(
                    "添加到暂存架",
                    if action == "folder" {
                        Pick::Folders
                    } else {
                        Pick::Files
                    },
                )?;
                self.shelf_add(paths)
            }
            "locate" if self.store.shelf_paths.iter().any(|p| p == path) => {
                let p = path.to_owned();
                let test = self.intercept("shelf:locate");
                self.worker(
                    move || Path::new(&p).exists() && (test || shell::locate(p).is_ok()),
                    move |app, ok| {
                        app.reply(
                            req,
                            if ok {
                                Value::Null
                            } else {
                                json!("原文件已移动或无法访问，可从暂存架移除。")
                            },
                        )
                    },
                );
                return Ok(());
            }
            _ => Value::Null,
        };
        self.reply(req, result);
        Ok(())
    }
    pub(super) fn drag(&mut self, req: Reply, files: Vec<String>) {
        if self.actions.dragging || files.is_empty() || files.len() > model::SHELF_LIMIT {
            self.reply(req, Value::Null);
            return;
        }
        let snapshot = self.store.shelf_paths.clone();
        let selection: HashSet<_> = files.into_iter().collect();
        let todo = snapshot
            .iter()
            .filter(|p| selection.contains(*p))
            .cloned()
            .collect();
        let expected = selection.len();
        self.actions.dragging = true;
        self.worker(
            move || accessible(todo, false, Duration::from_millis(400)),
            move |app, valid| {
                if !app.live(req) || app.store.shelf_paths != snapshot {
                    app.actions.dragging = false;
                    app.reply(req, Value::Null);
                    return;
                }
                if valid.is_empty() {
                    app.actions.dragging = false;
                    app.reply(req, "暂时无法访问，请重试或移除失效项目。");
                    return;
                }
                if valid.len() != expected {
                    app.actions.dragging = false;
                    app.reply(
                        req,
                        format!(
                            "已选 {expected} 项，{} 项暂不可用，未拖出。请检查后重试。",
                            expected - valid.len()
                        ),
                    );
                    return;
                }
                let test = app.intercept(format!("shelf:drag:{}", valid.len()));
                app.shell
                    .send(Role::Finder, &json!({"type":"dragging","data":true}));
                app.worker(
                    move || test || shell::drag(&valid).is_ok(),
                    move |app, ok| {
                        app.actions.dragging = false;
                        app.shell
                            .send(Role::Finder, &json!({"type":"dragging","data":false}));
                        app.reply(
                            req,
                            if ok {
                                Value::Null
                            } else {
                                json!("无法拖出文件，请检查原文件是否仍然可用。")
                            },
                        );
                    },
                );
            },
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dropped_paths_order_and_bound() {
        let p: Vec<_> = (0..204).map(|n| format!("D:\\{n}")).collect();
        let (next, excess) = merge_shelf(&p[0..1], &p);
        assert!(excess);
        assert_eq!(next, &p[..200]);
        assert_eq!(merge_shelf(&next, &p[1..4]), (next, false));
        let a = tempfile::tempdir().unwrap();
        let d = a.path().to_string_lossy().into_owned();
        let file = a.path().join("test.txt");
        std::fs::write(&file, b"test").unwrap();
        let file = file.to_string_lossy().to_string();
        let v = vec![format!("{d}\\gone"), file.clone(), d.clone()];
        assert_eq!(
            accessible(v.clone(), true, Duration::from_secs(2)),
            std::slice::from_ref(&d)
        );
        assert_eq!(accessible(v, false, Duration::from_millis(400)), [file, d]);
    }
}
