//! Coalesced, non-recursive notifications for known browser partial files.
//! No permanent worker, browser integration, file contents or download history.
use std::{
    collections::HashMap,
    ffi::OsStr,
    hash::{Hash, Hasher},
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use windows::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath, KF_FLAG_DONT_VERIFY};
use windows_sys::Win32::{
    Foundation::{INVALID_HANDLE_VALUE, WAIT_FAILED, WAIT_OBJECT_0},
    Storage::FileSystem::*,
    System::Threading::WaitForSingleObject,
};

pub(crate) fn directory() -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DONT_VERIFY, None).ok()?;
        let path = p.to_string().ok().map(PathBuf::from);
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0.cast()));
        path
    }
}
fn wide(p: &OsStr) -> Vec<u16> {
    p.encode_wide().chain([0]).collect()
}
fn partials(dir: &Path) -> HashMap<u64, u64> {
    scan(dir, None)
}
fn scan(dir: &Path, mut names: Option<&mut HashMap<u64, PathBuf>>) -> HashMap<u64, u64> {
    let mut files = HashMap::new();
    for mask in ["*.crdownload", "*.part"] {
        let mut row = WIN32_FIND_DATAW::default();
        unsafe {
            let find = FindFirstFileW(wide(dir.join(mask).as_os_str()).as_ptr(), &mut row);
            if find == INVALID_HANDLE_VALUE {
                continue;
            }
            loop {
                if row.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)
                    == 0
                {
                    let mut key = std::hash::DefaultHasher::new();
                    let end = row
                        .cFileName
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(row.cFileName.len());
                    row.cFileName[..end].hash(&mut key);
                    if let Some(paths) = names.as_deref_mut() {
                        use std::os::windows::ffi::OsStringExt;
                        let name = std::ffi::OsString::from_wide(&row.cFileName[..end]);
                        paths.insert(key.finish(), dir.join(name).with_extension(""));
                    }
                    files.insert(
                        key.finish(),
                        (u64::from(row.nFileSizeHigh) << 32) | u64::from(row.nFileSizeLow),
                    );
                }
                if files.len() >= 64 || FindNextFileW(find, &mut row) == 0 {
                    break;
                }
            }
            FindClose(find);
        }
    }
    files
}
const STALL: Duration = Duration::from_secs(20);
#[derive(Default)]
struct Progress(HashMap<u64, (u64, Option<Instant>)>);
impl Progress {
    fn sample(
        &mut self,
        files: HashMap<u64, u64>,
        now: Instant,
        baseline: bool,
    ) -> Option<(usize, u64)> {
        self.0.retain(|k, _| files.contains_key(k));
        let (mut count, mut total) = (0, 0u64);
        for (key, bytes) in files {
            let (prev, active) = self.0.entry(key).or_default();
            if bytes > *prev && !baseline {
                *active = Some(now);
            }
            if bytes < *prev || active.is_some_and(|t| now.duration_since(t) >= STALL) {
                *active = None;
            }
            *prev = bytes;
            if active.is_some() {
                count += 1;
                total = total.saturating_add(bytes);
            }
        }
        (count > 0).then_some((count, total))
    }
}
pub(crate) struct Watch {
    handle: isize,
    folder: PathBuf,
    progress: Progress,
    unfinished: HashMap<u64, PathBuf>,
    pub(crate) done: Option<PathBuf>,
    pub(crate) link: bool,
    next: Instant,
}
impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            FindCloseChangeNotification(self.handle as _);
        }
    }
}
impl Watch {
    pub(crate) fn open(folder: PathBuf) -> Option<Self> {
        let handle = unsafe {
            FindFirstChangeNotificationW(
                wide(folder.as_os_str()).as_ptr(),
                0,
                FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_SIZE,
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut watch = Self {
            handle: handle as _,
            folder,
            progress: Progress::default(),
            unfinished: Default::default(),
            done: None,
            link: false,
            next: Instant::now(),
        };
        watch
            .progress
            .sample(partials(&watch.folder), Instant::now(), true);
        Some(watch)
    }
    /// Checked from the existing message pump. Only a signalled directory
    /// or an expiring transfer schedules a metadata read on a short-lived worker.
    pub(crate) fn due(&mut self, now: Instant) -> bool {
        if now < self.next {
            return false;
        }
        self.next = now + Duration::from_millis(800);
        matches!(
            unsafe { WaitForSingleObject(self.handle as _, 0) },
            WAIT_OBJECT_0 | WAIT_FAILED
        ) || self
            .progress
            .0
            .values()
            .any(|(_, t)| t.is_some_and(|start| now.duration_since(start) >= STALL))
    }
    pub(crate) fn read(mut self) -> (Option<Self>, Option<(usize, u64)>) {
        let status = unsafe { WaitForSingleObject(self.handle as _, 0) };
        if status == WAIT_FAILED
            || (status == WAIT_OBJECT_0
                && unsafe { FindNextChangeNotification(self.handle as _) } == 0)
            || !self.folder.is_dir()
        {
            return (None, None);
        }
        let mut names = HashMap::new();
        let files = scan(&self.folder, self.link.then_some(&mut names));
        if self.link {
            for (id, path) in self.unfinished.drain() {
                if !files.contains_key(&id)
                    && self.progress.0.get(&id).is_some_and(|(last, seen)| {
                        seen.is_some()
                            && path.symlink_metadata().is_ok_and(|m| {
                                m.is_file()
                                    && m.len() >= *last
                                    && m.modified()
                                        .ok()
                                        .and_then(|t| t.elapsed().ok())
                                        .is_some_and(|age| age.as_secs() < 15)
                            })
                    })
                {
                    self.done = Some(path);
                    break;
                }
            }
        }
        self.unfinished = names;
        let result = self.progress.sample(files, Instant::now(), false);
        (Some(self), result)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_growth_only_stale_paused_and_renamed_files_disappear() {
        let mut p = Progress::default();
        let now = Instant::now();
        assert_eq!(p.sample([(8, 700)].into(), now, true), None);
        assert_eq!(
            p.sample([(8, 700), (9, 10)].into(), now, false),
            Some((1, 10))
        );
        assert_eq!(
            p.sample([(8, 850), (9, 15)].into(), now, false),
            Some((2, 865))
        );
        assert_eq!(p.sample([(8, 850)].into(), now + STALL, false), None);
        assert_eq!(
            p.sample([(8, 960)].into(), now + STALL, false),
            Some((1, 960))
        );
        assert_eq!(p.sample(HashMap::new(), now + STALL, false), None);
    }
    #[test]
    fn actual_directory_event_and_partial_metadata() {
        let tmp = std::env::temp_dir().join(format!(
            "luma-island-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        ));
        std::fs::create_dir(&tmp).unwrap();
        let mut w = Watch::open(tmp.clone()).unwrap();
        let part = tmp.join("test.crdownload");
        std::fs::write(&part, [1; 512]).unwrap();
        std::fs::write(tmp.join("ignore.txt"), [2; 25]).unwrap();
        assert!(w.due(Instant::now()));
        let (w, live) = w.read();
        assert_eq!(live, Some((1, 512)));
        std::fs::rename(&part, tmp.join("final.bin")).unwrap();
        let (w, live) = w.unwrap().read();
        assert_eq!(live, None);
        drop(w);
        for f in ["ignore.txt", "final.bin"] {
            std::fs::remove_file(tmp.join(f)).unwrap();
        }
        std::fs::remove_dir(tmp).unwrap();
    }
}
