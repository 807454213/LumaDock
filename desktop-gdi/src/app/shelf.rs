//! Shelf records only contain references. Only an explicit drop on a named folder copies files.
use super::*;
use crate::platform::shell::{self, Row};
use std::path::Path;
#[derive(Default)]
pub(super) struct Session {
    pub undo: Vec<String>,
    groups: [Vec<String>; 3],
    busy: bool,
}
fn category(p: &str) -> u8 {
    match Path::new(p)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" | "heic" | "svg" => 1,
        "mp4" | "mov" | "mkv" | "avi" | "webm" | "mp3" | "m4a" | "flac" | "wav" => 2,
        "txt" | "md" | "doc" | "docx" | "pdf" | "xls" | "xlsx" | "ppt" | "pptx" | "csv" => 3,
        "zip" | "rar" | "7z" | "tar" | "gz" => 4,
        _ => 5,
    }
}
impl App {
    pub(super) fn copy_here(&mut self, req: Reply, target: &str, paths: Vec<String>) {
        let Some(dst) = self
            .store
            .folder_paths
            .iter()
            .find(|f| *f == target)
            .cloned()
        else {
            return;
        };
        if req.source.role == Role::Quick && !self.begin_folder_drop() {
            return;
        }
        let n = paths.len();
        if n == 0
            || self.shelf.busy
            || !self.confirm(
                "复制到常用文件夹",
                &format!("复制 {n} 项到\n{dst}\n\n保留原件，同名文件自动重命名。"),
            )
        {
            self.end_folder_drop(req.frame);
            return;
        }
        if self.intercept(format!("copy:{n}")) {
            self.end_folder_drop(req.frame);
            return;
        }
        self.shelf.busy = true;
        self.worker(
            move || shell::copy_here(&paths, &dst).is_ok(),
            move |app, ok| {
                app.shelf.busy = false;
                app.end_folder_drop(req.frame);
                let msg = if ok {
                    format!("已复制 {n} 项")
                } else {
                    "复制已取消或未全部完成，请检查目标目录。".into()
                };
                if app.live(req) {
                    app.reply(req, msg)
                } else if !ok {
                    app.info("复制到常用文件夹", &msg)
                }
            },
        );
    }
    pub(super) fn expire_on_resume(&mut self) {
        if self.store.num("shelfTTL") > 1. {
            self.expire_shelf()
        }
    }
    pub(super) fn expire_shelf(&mut self) {
        self.cancel(Timer::ExpireShelf);
        let ttl = self.store.prefs["shelfTTL"].as_u64().unwrap_or(0);
        if ttl == 0 {
            return;
        }
        let now = epoch_ms();
        let mut next = Vec::new();
        let mut wait = 86400000;
        for p in &self.store.shelf_paths {
            let start = self
                .store
                .extra
                .get("shelfTimes")
                .and_then(|map| map[p].as_u64())
                .unwrap_or(now);
            let until = start.saturating_add(ttl);
            if ttl != 1 && until > now {
                wait = wait.min(until - now);
                next.push(p.clone());
            }
        }
        if next.len() != self.store.shelf_paths.len() {
            if self.actions.dragging {
                self.schedule(Timer::ExpireShelf, 10000);
                return;
            }
            self.shelf.undo = self.store.shelf_paths.clone();
            if !self.save_shelf(next.clone()).is_null() {
                self.schedule(Timer::ExpireShelf, 60000);
                return;
            }
        }
        if !next.is_empty() {
            self.schedule(Timer::ExpireShelf, wait.max(1000));
        }
    }
    pub(super) fn shelf_tools(&mut self, req: Reply, arg: &Value) -> Result<()> {
        if let Some(p) = arg["peek"]
            .as_str()
            .filter(|p| self.store.shelf_paths.iter().any(|x| x == p))
        {
            let path = p.to_owned();
            self.worker(move||{
                let Ok(meta)=fs::metadata(&path)else{return json!("路径暂时不可用")};
                let info=if meta.is_dir(){"文件夹".to_string()}else{format!("{:.1} KiB",meta.len() as f64/1024.)};
                json!({"peek":{"image":crate::services::icons::preview(&path),"path":path,"info":format!("{info}  ·  空格收起")}})
            },move|a,res|if a.live(req){a.reply(req,res)});
            return Ok(());
        }
        let paths = self.store.shelf_paths.clone();
        let selected: Vec<_> = strings(&arg["selected"])
            .into_iter()
            .filter(|p| paths.contains(p))
            .collect();
        let mut rows = vec![
            Row::item(1, "全选"),
            Row::item(2, "取消选择"),
            Row::item(3, "检查失效路径"),
            Row::Entry(4, "撤销上次清空".into(), false, !self.shelf.undo.is_empty()),
            Row::Sep,
        ];
        rows.push(Row::Sub(
            "按类型选择".into(),
            ["图片", "视频与音频", "文档", "压缩包", "其他"]
                .iter()
                .enumerate()
                .map(|(i, k)| Row::item(11 + i as u32, *k))
                .collect(),
        ));
        let mut groups = vec![];
        for i in 0..3 {
            groups.push(Row::Entry(
                20 + i,
                format!("将所选项存为临时组 {}", i + 1),
                false,
                !selected.is_empty(),
            ));
            groups.push(Row::Entry(
                30 + i,
                format!(
                    "选中临时组 {} · {} 项",
                    i + 1,
                    self.shelf.groups[i as usize]
                        .iter()
                        .filter(|p| paths.contains(p))
                        .count()
                ),
                false,
                !self.shelf.groups[i as usize].is_empty(),
            ));
        }
        rows.push(Row::Sub("临时分组 · 退出后释放".into(), groups));
        let times = [0u64, 3600000, 86400000, 1];
        rows.push(Row::Sub(
            "自动移除记录".into(),
            ["关闭", "1 小时后", "24 小时后", "下次启动时"]
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    Row::Entry(
                        40 + i as u32,
                        t.to_string(),
                        self.store.prefs["shelfTTL"].as_u64().unwrap_or(0) == times[i],
                        true,
                    )
                })
                .collect(),
        ));
        rows.push(Row::item(50, "从最近下载中选取…"));
        let choice = self.plus_popup(&rows)?;
        let data = match choice {
            1 => json!({"selected":paths}),
            2 => json!({"selected":[]}),
            3 => {
                self.worker(move||{let valid=files::accessible(paths.clone(),false,Duration::from_secs(3));paths.into_iter().filter(|p|!valid.contains(p)).collect::<Vec<_>>()},
                move|a,bad|{if a.live(req){a.reply(req,json!({"missing":bad,"message":format!("{} 项暂不可用或超时，未删除记录",bad.len())}))}});
                return Ok(());
            }
            4 => {
                let old = self.shelf.undo.clone();
                let r = self.shelf_add(old);
                if r.is_null() {
                    self.shelf.undo.clear();
                    json!("已恢复记录")
                } else {
                    r
                }
            }
            11..=15 => {
                json!({"selected":paths.iter().filter(|p|category(p)==(choice-10) as u8).collect::<Vec<_>>()})
            }
            20..=22 => {
                self.shelf.groups[(choice - 20) as usize] = selected;
                json!("已保存临时分组")
            }
            30..=32 => {
                json!({"selected":self.shelf.groups[(choice-30) as usize].iter().filter(|p|paths.contains(p)).collect::<Vec<_>>()})
            }
            40..=43 => {
                let ttl = times[(choice - 40) as usize];
                let now = epoch_ms();
                self.store.set(|c| {
                    c.prefs["shelfTTL"] = json!(ttl);
                    let mut map = json!({});
                    if ttl > 1 {
                        for p in paths {
                            map[&p] = json!(now);
                        }
                    }
                    c.extra.insert("shelfTimes".to_string(), map);
                })?;
                self.cancel(Timer::ExpireShelf);
                if ttl > 1 {
                    self.schedule(Timer::ExpireShelf, ttl)
                }
                json!("已更新自动移除设置，原文件不受影响")
            }
            50 => {
                self.recent_downloads();
                Value::Null
            }
            _ => Value::Null,
        };
        self.reply(req, data);
        Ok(())
    }
    pub(super) fn plus_popup(&self, rows: &[Row]) -> Result<u32> {
        if self.paths.test {
            return Ok(0);
        }
        self.shell.modal(true);
        let parent = if self.ui.panel.is_some() {
            Role::Quick
        } else {
            Role::Settings
        };
        let result = shell::popup(self.shell.hwnd(parent), rows);
        self.shell.modal(false);
        result
    }
    pub(super) fn recent_downloads(&mut self) {
        if self.paths.test {
            return;
        }
        self.worker(
            || {
                let mut files = Vec::new();
                if let Some(dir) =
                    crate::services::transfers::directory().and_then(|p| fs::read_dir(p).ok())
                {
                    for f in dir.flatten() {
                        let p = f.path();
                        if matches!(
                            p.extension().and_then(|e| e.to_str()),
                            Some("part" | "crdownload" | "tmp" | "download")
                        ) {
                            continue;
                        }
                        if let Ok(m) = f.metadata() {
                            if m.is_file() {
                                if let Ok(t) = m.modified() {
                                    files.push((t, p));
                                    if files.len() > 24 {
                                        files.sort_unstable_by(|a, b| b.0.cmp(&a.0));
                                        files.truncate(12);
                                    }
                                }
                            }
                        }
                    }
                }
                files.sort_unstable_by(|a, b| b.0.cmp(&a.0));
                files.truncate(12);
                files
            },
            |a, files| {
                if files.is_empty() {
                    a.info("最近下载", "未发现已完成的下载文件。");
                    return;
                }
                let list = files
                    .iter()
                    .enumerate()
                    .map(|(i, (_, p))| {
                        Row::item(
                            i as u32 + 1,
                            format!(
                                "暂存   {}",
                                p.file_name().unwrap_or_default().to_string_lossy()
                            ),
                        )
                    })
                    .collect::<Vec<_>>();
                if let Ok(i @ 1..) = a.plus_popup(&list) {
                    if let Some((_, path)) = files.get(i as usize - 1) {
                        let err = a.shelf_add(vec![path.to_string_lossy().into_owned()]);
                        if let Some(msg) = err.as_str() {
                            a.info("最近下载", msg)
                        }
                    }
                }
            },
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn file_kinds() {
        assert_eq!(category("a.PnG"), 1);
        assert_eq!(category("archive.tar.gz"), 4);
        assert_eq!(category("a.mp4"), 2);
        assert_eq!(category("no-extension"), 5);
    }
}
