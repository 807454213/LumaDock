use crate::model::geometry::{Monitor, Rect};
use crate::model::views::Role;
use crate::Result;
use serde_json::Value;
use std::ptr::{null, null_mut};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
    path::Path,
    sync::mpsc,
};
use windows_sys::core::BOOL;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{LibraryLoader::GetModuleHandleW, RemoteDesktop::*},
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};

mod display;
pub mod input;
pub mod observer;
pub mod shell;
pub mod startup;
mod windows_host;
pub use windows_host::*;

pub const WAKE: u32 = WM_APP + 88;
const TRAY: u32 = WM_APP + 89;
const SHOW: u32 = WM_APP + 90;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Source {
    pub role: Role,
    pub generation: u64,
}

pub enum Event {
    Close(Role),
    Quit,
    FocusSettings,
    Preferences,
    Update,
    Menu,
    Hotkey(usize),
    Display(bool),
    SessionLocked(bool),
    Resume,
    ClockChanged,
    PowerChanged,
    TrayRestart,
    Blur(u64),

    Message(Source, Value),
    Input(Role, HWND, crate::ui::Input),
    Notice(Source, Value),
}

thread_local! {
    static EVENTS:RefCell<VecDeque<Event>>=const{RefCell::new(VecDeque::new())};
}
pub(crate) fn send(event: Event) {
    EVENTS.with(|q| q.borrow_mut().push_back(event));
}
pub fn poll() -> Option<Event> {
    EVENTS.with(|q| q.borrow_mut().pop_front())
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
pub fn text(buffer: &[u16]) -> String {
    String::from_utf16_lossy(&buffer[..buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len())])
}
fn rect(r: RECT) -> Rect {
    Rect::new(
        r.left as f64,
        r.top as f64,
        (r.right - r.left) as f64,
        (r.bottom - r.top) as f64,
    )
}
unsafe extern "system" fn add_monitor(h: HMONITOR, _: HDC, _: *mut RECT, ctx: LPARAM) -> BOOL {
    let screens = &mut *(ctx as *mut Vec<Monitor>);
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(h, &mut info.monitorInfo) == 0 {
        return 1;
    }
    let mut dx = 96;
    let mut dy = 96;
    let _ = GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    let mut device = DISPLAY_DEVICEW {
        cb: size_of::<DISPLAY_DEVICEW>() as u32,
        ..Default::default()
    };
    EnumDisplayDevicesW(info.szDevice.as_ptr(), 0, &mut device, 0);
    let id = text(&info.szDevice);
    let mut name = text(&device.DeviceString);
    if name.is_empty() {
        name = "显示器".into()
    }
    let a = info.monitorInfo;
    screens.push(Monitor {
        id,
        name,
        primary: a.dwFlags & MONITORINFOF_PRIMARY != 0,
        bounds: rect(a.rcMonitor),
        available: rect(a.rcWork),
        scale: (dx as f64 / 96.).max(1.),
    });
    1
}
pub fn monitors() -> Vec<Monitor> {
    let mut list: Vec<Monitor> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            null_mut(),
            null(),
            Some(add_monitor),
            (&mut list as *mut Vec<Monitor>) as isize,
        );
    }
    list.sort_by_key(|m| !m.primary);
    display::identify(&mut list);
    list
}
pub fn cursor() -> (f64, f64) {
    unsafe {
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt) == 0 {
            // The secure desktop may deny access while locked. (0,0) would
            // incorrectly look like an intentional top-edge dwell.
            return (-1.0e9, -1.0e9);
        }
        (pt.x as f64, pt.y as f64)
    }
}
pub fn last_error() -> Box<dyn std::error::Error> {
    std::io::Error::last_os_error().into()
}

pub struct Apartment;
impl Apartment {
    pub fn start() -> Result<Self> {
        unsafe {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        Self::worker()
    }
    pub fn worker() -> Result<Self> {
        unsafe {
            windows::Win32::System::Ole::OleInitialize(None)?;
        }
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { windows::Win32::System::Ole::OleUninitialize() }
    }
}

/// Keep servicing synchronous Win32 calls during teardown. No posted input,
/// timers or user actions are dispatched after the application starts exiting.
pub fn finish_service(worker: std::thread::JoinHandle<()>, deadline: std::time::Instant) {
    use std::os::windows::io::AsRawHandle;
    let handle = worker.as_raw_handle();
    let mut msg = MSG::default();
    while let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) {
        let ms = left.as_millis().clamp(1, 3000) as u32;
        // SAFETY: the JoinHandle owns the thread handle until this wait returns.
        // PeekMessage dispatches sent messages even with PM_NOREMOVE.
        unsafe {
            match MsgWaitForMultipleObjectsEx(1, &handle, ms, QS_SENDMESSAGE, MWMO_INPUTAVAILABLE) {
                WAIT_OBJECT_0 => {
                    let _ = worker.join();
                    break;
                }
                1 => {
                    PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE | PM_QS_SENDMESSAGE);
                }
                _ => break,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use windows_sys::core::w;

    #[test]
    fn service_can_message_the_owner_while_exiting() {
        // No visible window, hooks, app bars or changes to the user's desktop.
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                w!("STATIC"),
                w!("Luma"),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        } as usize;
        assert_ne!(hwnd, 0);
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let mut length = 0;
            let result = unsafe {
                SendMessageTimeoutW(
                    hwnd as HWND,
                    WM_GETTEXTLENGTH,
                    0,
                    0,
                    SMTO_BLOCK,
                    1500,
                    &mut length,
                )
            };
            let _ = tx.send((result != 0, length));
        });
        finish_service(worker, Instant::now() + Duration::from_secs(2));
        unsafe {
            DestroyWindow(hwnd as HWND);
        }
        assert_eq!(rx.try_recv().unwrap(), (true, 4));
    }
}
