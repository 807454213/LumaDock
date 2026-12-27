//! Window enumeration and activation keep HWNDs and monitor rectangles in
//! physical pixels. Never wait for another process to handle WM_GETTEXT.
use super::*;
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};

fn shell(class: &str) -> bool {
    [
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
        "WorkerW",
        "Progman",
        "Windows.UI.Core.CoreWindow",
        "TaskListThumbnailWnd",
        "MultitaskingViewFrame",
        "NotifyIconOverflowWindow",
    ]
    .iter()
    .any(|s| s.eq_ignore_ascii_case(class))
}
unsafe fn name(w: HWND) -> Option<String> {
    let mut buf = [0u16; 256];
    let n = GetClassNameW(w, buf.as_mut_ptr(), buf.len() as i32);
    (n > 0).then(|| text(&buf))
}
pub(super) unsafe fn title(w: HWND) -> Option<String> {
    if w.is_null() || IsWindowVisible(w) == 0 || w == GetShellWindow() {
        return None;
    }
    let ex = GetWindowLongW(w, GWL_EXSTYLE) as u32;
    if ex & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) != 0
        || (ex & WS_EX_APPWINDOW == 0 && !GetWindow(w, GW_OWNER).is_null())
    {
        return None;
    }
    let mut cloak = 0u32;
    if DwmGetWindowAttribute(w, DWMWA_CLOAKED as u32, (&mut cloak as *mut u32).cast(), 4) == 0
        && cloak != 0
    {
        return None;
    }
    if shell(&name(w)?) {
        return None;
    }

    let mut buf = [0u16; 1024];
    if GetWindowTextW(w, buf.as_mut_ptr(), buf.len() as i32) == 0 {
        return None;
    }
    let t = text(&buf).trim().to_string();
    (!t.is_empty()).then_some(t)
}
unsafe fn image(pid: u32) -> String {
    let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if h.is_null() {
        return String::new();
    }
    let mut buf = vec![0u16; 32768];
    let mut n = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut n);
    CloseHandle(h);
    if ok == 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buf[..n as usize])
    }
}
// Fullscreen browser windows can retain WS_CAPTION or an invisible resize
// border. Check the client area in physical screen coordinates in that case.
fn fills_monitor(rect: RECT, screen: RECT) -> bool {
    rect.left.abs_diff(screen.left) <= 1
        && rect.right.abs_diff(screen.right) <= 1
        && rect.top.abs_diff(screen.top) <= 1
        && rect.bottom.abs_diff(screen.bottom) <= 1
}

unsafe fn monitor_rect(w: HWND) -> Option<RECT> {
    let mut m = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut m) == 0 {
        return None;
    }
    Some(m.rcMonitor)
}

unsafe fn fullscreen(w: HWND) -> Option<RECT> {
    if IsIconic(w) != 0 {
        return None;
    }
    let screen = monitor_rect(w)?;
    fullscreen_on(w, screen).then_some(screen)
}

unsafe fn fullscreen_on(w: HWND, screen: RECT) -> bool {
    let mut bounds = RECT::default();
    if GetWindowRect(w, &mut bounds) == 0 {
        return false;
    }
    if GetWindowLongW(w, GWL_STYLE) as u32 & WS_CAPTION != WS_CAPTION
        && fills_monitor(bounds, screen)
    {
        return true;
    }
    if bounds.left > screen.left.saturating_add(1)
        || bounds.top > screen.top.saturating_add(1)
        || bounds.right < screen.right.saturating_sub(1)
        || bounds.bottom < screen.bottom.saturating_sub(1)
    {
        return false;
    }
    let mut client = RECT::default();
    let mut origin = POINT::default();
    if GetClientRect(w, &mut client) == 0 || ClientToScreen(w, &mut origin) == 0 {
        return false;
    }
    let area = RECT {
        left: origin.x,
        top: origin.y,
        right: origin.x.saturating_add(client.right),
        bottom: origin.y.saturating_add(client.bottom),
    };
    fills_monitor(area, screen)
}
#[test]
fn fullscreen_geometry_uses_monitor_not_work_area() {
    // Secondary monitor left of the primary; tolerate physical-pixel rounding.
    let screen = RECT {
        left: -2560,
        top: -360,
        right: 0,
        bottom: 1080,
    };
    assert!(fills_monitor(screen, screen));
    assert!(fills_monitor(
        RECT {
            left: -2561,
            top: -359,
            right: 1,
            bottom: 1079
        },
        screen
    ));
    for window in [
        RECT {
            top: -321,
            ..screen
        }, // maximized below the reserved top bar
        RECT {
            bottom: 1032,
            ..screen
        }, // work area excludes the taskbar
        RECT {
            right: -1280,
            ..screen
        }, // split view
        RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        }, // another monitor
        RECT {
            right: 1920,
            ..screen
        }, // spans two monitors
    ] {
        assert!(!fills_monitor(window, screen));
    }
}

pub(super) fn equal(a: RECT, b: RECT) -> bool {
    (a.top, a.bottom, a.left, a.right) == (b.top, b.bottom, b.left, b.right)
}
pub(super) unsafe fn frame() -> Value {
    frame_for(GetForegroundWindow())
}

pub(super) unsafe fn frame_for(w: HWND) -> Value {
    let mut pid = 0;
    if w.is_null()
        || IsIconic(w) != 0
        || IsWindowVisible(w) == 0
        || GetWindowThreadProcessId(w, &mut pid) == 0
    {
        return Value::Null;
    }
    let Some(c) = name(w) else { return Value::Null };
    if shell(&c) || c == "#32768" {
        return Value::Null;
    }
    // Invisible resize borders can overlap an adjacent monitor. Resolve
    // the owning display even for windows maximized below the AppBar.
    let Some(bounds) = monitor_rect(w) else {
        return Value::Null;
    };
    let maximized = IsZoomed(w) != 0;
    let full = fullscreen_on(w, bounds);
    json!({"pid":pid,"left":bounds.left,"right":bounds.right,"top":bounds.top,"bottom":bounds.bottom,
        "fullscreen":full,"maximized":maximized,"hwnd":w as usize})
}
unsafe extern "system" fn enumerate(w: HWND, param: LPARAM) -> BOOL {
    // SAFETY: EnumWindows calls this synchronously before handles() returns.
    let items = &mut *(param as *mut Vec<HWND>);
    items.push(w);
    1
}
unsafe fn handles() -> Vec<HWND> {
    let mut windows = Vec::new();
    EnumWindows(Some(enumerate), (&mut windows as *mut Vec<HWND>) as isize);
    windows
}
pub(super) unsafe fn list() -> Value {
    let mut paths = HashMap::new();
    let mut active = std::collections::HashSet::new();
    let mut entries = vec![];
    for w in handles() {
        let mut pid = 0;
        if GetWindowThreadProcessId(w, &mut pid) == 0 || pid == std::process::id() {
            continue;
        }
        let Some(label) = title(w) else { continue };
        active.insert(w as usize);
        let path = paths.entry(pid).or_insert_with(|| image(pid));
        entries.push(
            json!({"hwnd":(w as usize).to_string(),"pid":pid,"path":path,"title":label,
            "maximized":IsZoomed(w)!=0,"fullscreen":fullscreen(w).is_some()}),
        );
    }
    LISTED.with(|set| set.replace(active));
    Value::Array(entries)
}
pub(super) unsafe fn toggle(w: HWND) -> bool {
    if title(w).is_none() {
        return false;
    }
    let iconic = IsIconic(w) != 0;
    if !iconic && GetForegroundWindow() == w {
        return ShowWindowAsync(w, SW_MINIMIZE) != 0;
    }
    if iconic && ShowWindowAsync(w, SW_RESTORE) == 0 {
        return false;
    }
    SetForegroundWindow(w) != 0 || GetForegroundWindow() == w
}
pub(super) unsafe fn minimize_all() -> bool {
    for w in handles() {
        let mut pid = 0;
        if IsIconic(w) != 0
            || GetWindowThreadProcessId(w, &mut pid) == 0
            || pid == std::process::id()
            || title(w).is_none()
        {
            continue;
        }
        let path = image(pid);
        let base = Path::new(&path)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        if !matches!(
            base.as_str(),
            "" | "lumadock"
                | "luma-dock"
                | "electron"
                | "mydock"
                | "dock"
                | "dock_64"
                | "shellexperiencehost"
                | "startmenuexperiencehost"
                | "searchhost"
                | "textinputhost"
                | "lockapp"
                | "systemsettingsbroker"
        ) {
            ShowWindowAsync(w, SW_MINIMIZE);
        }
    }
    true
}
pub(super) unsafe fn trash() -> Value {
    let mut info = SHQUERYRBINFO {
        cbSize: size_of::<SHQUERYRBINFO>() as u32,
        ..Default::default()
    };
    if SHQueryRecycleBinW(null(), &mut info) < 0 {
        return Value::Null;
    }
    let (bytes, count) = (info.i64Size, info.i64NumItems);
    json!({"bytes":bytes,"count":count})
}
fn keystroke(key: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}
pub(super) unsafe fn notifications(key: u16) -> bool {
    if [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN, key]
        .iter()
        .any(|k| GetAsyncKeyState(*k as i32) < 0)
    {
        return false;
    }
    let batch = [
        keystroke(VK_LWIN, KEYEVENTF_EXTENDEDKEY),
        keystroke(key, 0),
        keystroke(key, KEYEVENTF_KEYUP),
        keystroke(VK_LWIN, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP),
    ];
    let n = size_of::<INPUT>() as i32;
    match SendInput(4, batch.as_ptr(), n) {
        4 => true,
        0 => false,
        sent => {
            let release = if sent == 2 { &batch[2..] } else { &batch[3..] };
            SendInput(release.len() as u32, release.as_ptr(), n);
            false
        }
    }
}
