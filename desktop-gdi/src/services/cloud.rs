//! Optional NetEase accessibility fallback on a separate media worker.
//! The player must match by process, current title and accessible rail geometry.
use serde_json::Value;
use std::{
    ffi::c_void,
    fs,
    ptr::{null, null_mut},
    time::{Duration, Instant, SystemTime},
};
use windows::{
    core::{IUnknown, Interface},
    Win32::{Foundation::HWND as Window, System::Variant::VARIANT, UI::Accessibility::*},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::ScreenToClient,
        System::Threading::*,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
};

#[derive(Default)]
pub(super) struct Cloud {
    view: usize,
    rail: Option<IAccessible>,
    retry: Option<Instant>,
    last: Option<(SystemTime, String, String, f64)>,
}
fn renderer(title: &str) -> Option<HWND> {
    if title.trim().is_empty() {
        return None;
    }
    let prefix = format!("{} - ", title.to_lowercase());
    let mut h = null_mut();
    unsafe {
        for _ in 0..128 {
            h = FindWindowExW(null_mut(), h, w!("OrpheusBrowserHost"), null());
            if h.is_null() {
                break;
            }
            let mut text = [0u16; 1024];
            let n = GetWindowTextW(h, text.as_mut_ptr(), 1024);
            if !String::from_utf16_lossy(&text[..n.max(0) as usize])
                .to_lowercase()
                .starts_with(&prefix)
            {
                continue;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(h, &mut pid);
            let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if p.is_null() {
                continue;
            }
            let mut size = 1024;
            let ok = QueryFullProcessImageNameW(p, 0, text.as_mut_ptr(), &mut size);
            CloseHandle(p);
            if ok == 0
                || !String::from_utf16_lossy(&text[..size as usize])
                    .to_ascii_lowercase()
                    .ends_with(r"\cloudmusic.exe")
            {
                continue;
            }
            let mut view = h;
            for class in [
                w!("CefBrowserWindow"),
                w!("Chrome_WidgetWin_0"),
                w!("Chrome_RenderWidgetHostHWND"),
            ] {
                view = FindWindowExW(view, null_mut(), class, null());
                if view.is_null() {
                    break;
                }
            }
            if !view.is_null() {
                return Some(view);
            }
        }
    }
    None
}
fn children(node: &IAccessible) -> Option<Vec<Option<IAccessible>>> {
    unsafe {
        let n = node.accChildCount().ok()?.clamp(0, 256) as usize;
        if n == 0 {
            return Some(vec![]);
        }
        let mut a = vec![VARIANT::default(); n];
        let mut got = 0;
        AccessibleChildren(node, 0, &mut a, &mut got).ok()?;
        Some(
            a.iter()
                .take(got as usize)
                .map(|x| {
                    windows::Win32::System::Com::IDispatch::try_from(x)
                        .and_then(|d| d.cast())
                        .or_else(|_| IUnknown::try_from(x).and_then(|i| i.cast()))
                        .ok()
                })
                .collect(),
        )
    }
}
fn rail(node: &IAccessible) -> bool {
    unsafe { node.get_accName(&VARIANT::from(0i32)) }.is_ok_and(|v| v == "播放进度调节")
}
fn find(node: IAccessible, depth: u8, left: &mut u32) -> Option<IAccessible> {
    if *left == 0 || depth > 20 {
        return None;
    }
    *left -= 1;
    if rail(&node) {
        return Some(node);
    }
    for c in children(&node)?.into_iter().rev().flatten() {
        if *left == 0 {
            break;
        }
        if let Some(p) = find(c, depth + 1, left) {
            return Some(p);
        }
    }
    None
}
fn location(o: &IAccessible) -> Option<[i32; 4]> {
    let (mut x, mut y, mut w, mut h) = (0, 0, 0, 0);
    unsafe { o.accLocation(&mut x, &mut y, &mut w, &mut h, &VARIANT::from(0i32)) }.ok()?;
    Some([x, y, w, h])
}
fn geometry(node: &IAccessible) -> Option<([i32; 4], f64)> {
    if !rail(node) {
        return None;
    }
    let area = location(node)?;
    let [x, y, w, h] = area;
    if !(80..=32768).contains(&w) || !(1..=30).contains(&h) {
        return None;
    }
    let children = children(node)?;
    let [rx, ry, rw, rh] = location(children.get(1)?.as_ref()?)?;
    let [fx, fy, fw, fh] = location(children.get(2)?.as_ref()?)?;
    if rx.abs_diff(x) > 2
        || ry.abs_diff(y) > 2
        || rw.abs_diff(w) > 2
        || rh != h
        || fw < 0
        || fw > w + 1
        || fw > 0 && (fx.abs_diff(x) > 2 || fy.abs_diff(y) > 2 || fh != h)
    {
        return None;
    }
    Some((area, (fw as f64 / w as f64).min(1.)))
}
struct Dpi(DPI_AWARENESS_CONTEXT);
impl Dpi {
    fn enter() -> Self {
        Self(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) })
    }
}
impl Drop for Dpi {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                SetThreadDpiAwarenessContext(self.0);
            }
        }
    }
}

fn track_duration(data: &Value, title: &str, artist: &str) -> f64 {
    let mut duration = 0.;
    for entry in data["list"].as_array().into_iter().flatten() {
        let t = &entry["track"];
        if !t["name"]
            .as_str()
            .is_some_and(|s| s.eq_ignore_ascii_case(title))
        {
            continue;
        }
        let names: Vec<_> = t["artists"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|i| i["name"].as_str())
            .collect();
        if !names.join("/").eq_ignore_ascii_case(artist)
            && !names
                .first()
                .is_some_and(|s| s.eq_ignore_ascii_case(artist))
        {
            continue;
        }
        let Some(ms) = t["duration"].as_f64() else {
            continue;
        };
        if duration > 0. && duration != ms {
            return 0.;
        }
        duration = ms;
    }
    duration / 1000.
}
impl Cloud {
    fn duration(&mut self, title: &str, artist: &str) -> Option<f64> {
        let path = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join(r"NetEase\CloudMusic\webdata\file\playingList");
        let info = fs::metadata(&path).ok()?;
        if info.len() > 16 * 1024 * 1024 {
            return None;
        }
        let m = info.modified().ok()?;
        if let Some((when, t, a, d)) = &self.last {
            if m == *when && t == title && a == artist {
                return Some(*d);
            }
        }
        let mut raw = String::new();
        use std::io::Read;
        fs::File::open(path)
            .ok()?
            .take(16 * 1024 * 1024)
            .read_to_string(&mut raw)
            .ok()?;
        let d = track_duration(
            &serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?,
            title,
            artist,
        );
        self.last = Some((m, title.into(), artist.into(), d));
        Some(d)
    }
    fn locate(&mut self, title: &str) -> Option<([i32; 4], f64)> {
        let view = renderer(title)?;
        if self.view != view as usize {
            self.rail = None;
            self.view = view as usize;
            self.retry = None
        }
        if self.rail.is_none() {
            if self.retry.is_some_and(|t| t > Instant::now()) {
                return None;
            }
            self.retry = Some(Instant::now() + Duration::from_secs(3));
            let mut raw: *mut c_void = null_mut();
            unsafe {
                AccessibleObjectFromWindow(Window(view), 0xfffffffc, &IAccessible::IID, &mut raw)
                    .ok()?;
                if raw.is_null() {
                    return None;
                }
                self.rail = find(IAccessible::from_raw(raw), 0, &mut 300);
            }
        }
        let result = geometry(self.rail.as_ref()?);
        if result.is_none() {
            self.rail = None
        }
        result
    }
    pub fn extend(&mut self, v: &mut Value) {
        if v["seek"] == true && v["duration"].as_f64().unwrap_or_default() > 0. {
            return;
        }
        let _dpi = Dpi::enter();
        let title = v["title"].as_str().unwrap_or_default();
        let Some((_, part)) = self.locate(title) else {
            return;
        };
        let mut len = v["duration"].as_f64().unwrap_or_default();
        if len <= 0. {
            len = self
                .duration(title, v["artist"].as_str().unwrap_or_default())
                .unwrap_or_default()
        }
        let max = if len <= 0. { 100. } else { len };
        v["duration"] = len.into();
        v["position"] = (max * part).into();
        v["seekMax"] = max.into();
        v["seekMin"] = 0.into();
        v["seek"] = true.into();
        v["percent"] = (len <= 0.).into();
        v["cloudProgress"] = true.into();
        v["updatedAt"] = chrono::Utc::now().timestamp_millis().into();
    }
    pub fn seek(&mut self, title: &str, f: f64) -> bool {
        if !(0.0..=1.0).contains(&f) {
            return false;
        }
        let _dpi = Dpi::enter();
        let Some(([x, y, w, h], _)) = self.locate(title) else {
            return false;
        };
        let view = self.view as HWND;
        let mut p = POINT {
            x: x.saturating_add(((w - 1) as f64 * f).round() as i32),
            y: y.saturating_add(h / 2),
        };
        let mut rect = RECT::default();
        unsafe {
            if renderer(title) != Some(view)
                || ScreenToClient(view, &mut p) == 0
                || GetClientRect(view, &mut rect) == 0
                || !(0..rect.right.min(32768)).contains(&p.x)
                || !(0..rect.bottom.min(32768)).contains(&p.y)
            {
                return false;
            }
            let xy = ((p.y << 16) | p.x) as isize;
            for (msg, wp) in [(WM_MOUSEMOVE, 0), (WM_LBUTTONDOWN, 1), (WM_LBUTTONUP, 0)] {
                if PostMessageW(view, msg, wp, xy) == 0 {
                    return false;
                }
            }
        }
        for _ in 0..10 {
            std::thread::sleep(Duration::from_millis(60));
            if self
                .locate(title)
                .is_some_and(|(_, now)| (now - f).abs() <= 0.012)
            {
                return true;
            }
        }
        false
    }
}
#[test]
fn ambiguous_titles_do_not_get_a_guessed_duration() {
    let mut data = serde_json::json!({"list":[{"track":{"name":"One","artists":[{"name":"A"}],"duration":123000}}]});
    assert_eq!(track_duration(&data, "One", "A"), 123.);
    let mut other = data["list"][0].clone();
    other["track"]["duration"] = 120000.into();
    data["list"].as_array_mut().unwrap().push(other);
    assert_eq!(track_duration(&data, "One", "A"), 0.);
}
