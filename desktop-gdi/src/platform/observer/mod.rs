//! A dedicated, message-driven STA owns WinEvent hooks, the hidden AppBar
//! and DWM thumbnails. It does not touch the graphics thread or user model.
//! The old WindowHost wire protocol remains a compatibility boundary.
use super::*;
use crate::services::live::Publisher;
use serde_json::json;
use std::{
    collections::HashSet,
    sync::atomic::{AtomicU32, Ordering},
};
use windows_sys::{
    core::{w, GUID},
    Win32::{
        Graphics::Dwm::*,
        System::{
            Power::{RegisterPowerSettingNotification, UnregisterPowerSettingNotification},
            Shutdown::LockWorkStation,
            Threading::GetCurrentThreadId,
        },
        UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
    },
};
mod appbar;
mod catalog;
mod thumbnail;

// The isolated desktop cannot take foreground focus from the user.
// Exercise the real Win32 monitor, style and client bounds queries there.
#[cfg(feature = "verification")]
pub fn fixture_frame(bounds: Rect, full: bool) -> Result<Value> {
    unsafe {
        let inset = if full { 0 } else { 40 };
        let hwnd = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            w!("STATIC"),
            null(),
            WS_POPUP | WS_VISIBLE,
            bounds.x as i32 + inset,
            bounds.y as i32 + inset,
            bounds.width as i32 - 2 * inset,
            bounds.height as i32 - 2 * inset,
            null_mut(),
            null_mut(),
            null_mut(),
            null(),
        );
        if hwnd.is_null() {
            return Err(last_error());
        }
        let mut value = catalog::frame_for(hwnd);
        DestroyWindow(hwnd);
        if value["fullscreen"] != full {
            return Err("unexpected Win32 fullscreen classification".into());
        }
        // This real fixture window shares our process. Model an external owner.
        value["pid"] = json!(0);
        Ok(value)
    }
}

const BAR_EVENT: u32 = WM_APP + 127;
const DISPLAY_ON: u32 = WM_APP + 128;
const EXPLORER: u32 = WM_APP + 129;
const FLASH: u32 = WM_APP + 131;
const CHANGED: u32 = WM_APP + 130;
const CHANGES: usize = 1;
const LAYOUT: usize = 2;
const ANIMATE: usize = 3;
const DISPLAY: GUID = GUID::from_u128(0x2b84c20e_ad23_4ddf_93db_05ffbd7efca5);
const CLASS: *const u16 = w!("LumaDock.DesktopObserver");
thread_local! {
    static OWNER:Cell<HWND>=const{Cell::new(null_mut())};
    static LISTED:RefCell<HashSet<usize>>=RefCell::new(HashSet::new());
    static SHELL:Cell<u32>=const{Cell::new(0)};
    static TASKBAR:Cell<u32>=const{Cell::new(0)};
    static DIMMED:Cell<bool>=const{Cell::new(false)};
}

// No borrowed pointer to the service escapes through a window procedure.
// Synchronous shell callbacks post work for the next outer message turn.
unsafe extern "system" fn proc(hwnd: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_NCHITTEST {
        return HTTRANSPARENT as isize;
    }
    if OWNER.with(Cell::get) == hwnd {
        if m != 0 && m == SHELL.with(Cell::get) && w == 0x8006 && l != 0 {
            // HSHELL_FLASH. A caption redraw alone is never a message.
            PostMessageW(hwnd, FLASH, 0, l);
            return 0;
        }
        if m != 0 && m == TASKBAR.with(Cell::get) {
            PostMessageW(hwnd, EXPLORER, 0, 0);
            return 0;
        }
        match m {
            WM_DISPLAYCHANGE => {
                SetTimer(hwnd, LAYOUT, 150, None);
            }
            BAR_EVENT if w == ABN_POSCHANGED as usize => {
                SetTimer(hwnd, LAYOUT, 150, None);
            }
            WM_POWERBROADCAST if w == PBT_POWERSETTINGCHANGE as usize && l != 0 => {
                // POWERBROADCAST_SETTING is valid only for this callback.
                let id = std::ptr::read_unaligned(l as *const GUID);
                let len = std::ptr::read_unaligned((l + 16) as *const u32);
                if len == 4
                    && (id.data1, id.data2, id.data3, id.data4)
                        == (DISPLAY.data1, DISPLAY.data2, DISPLAY.data3, DISPLAY.data4)
                {
                    let on = std::ptr::read_unaligned((l + 20) as *const u32) == 1;
                    if DIMMED.with(|d| d.replace(!on)) && on {
                        PostMessageW(hwnd, DISPLAY_ON, 0, 0);
                    }
                }
            }
            WM_CLOSE => {
                PostQuitMessage(0);
                return 0;
            }
            _ => {}
        }
    }
    DefWindowProcW(hwnd, m, w, l)
}
unsafe fn create_window(owner: HWND, preview: bool) -> HWND {
    let flags = WS_EX_TOOLWINDOW
        | WS_EX_NOACTIVATE
        | if preview {
            WS_EX_TOPMOST | WS_EX_TRANSPARENT
        } else {
            0
        };
    CreateWindowExW(
        flags,
        CLASS,
        w!(""),
        WS_POPUP,
        0,
        0,
        1,
        1,
        owner,
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    )
}
struct Window(HWND, isize);
impl Window {
    unsafe fn open() -> Option<Self> {
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: GetModuleHandleW(null()),
            lpszClassName: CLASS,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return None;
        }
        let hwnd = create_window(null_mut(), false);
        if hwnd.is_null() {
            return None;
        }
        OWNER.with(|v| v.set(hwnd));
        TASKBAR.with(|id| id.set(RegisterWindowMessageW(w!("TaskbarCreated"))));
        SHELL.with(|id| id.set(RegisterWindowMessageW(w!("SHELLHOOK"))));
        RegisterShellHookWindow(hwnd);
        let power = RegisterPowerSettingNotification(hwnd, &DISPLAY, DEVICE_NOTIFY_WINDOW_HANDLE);
        Some(Self(hwnd, power))
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        OWNER.with(|v| v.set(null_mut()));
        unsafe {
            if self.1 != 0 {
                UnregisterPowerSettingNotification(self.1);
            }
            DeregisterShellHookWindow(self.0);
            DestroyWindow(self.0);
        }
    }
}

unsafe extern "system" fn changed(
    _: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if object != 0 || child != 0 || hwnd.is_null() {
        return;
    }
    let listed = || LISTED.with(|set| set.borrow().contains(&(hwnd as usize)));
    match event {
        EVENT_OBJECT_LOCATIONCHANGE if hwnd != GetForegroundWindow() => return,
        EVENT_OBJECT_HIDE | EVENT_OBJECT_DESTROY | EVENT_OBJECT_CLOAKED => {
            if !listed() {
                return;
            }
        }
        EVENT_SYSTEM_FOREGROUND => {}
        _ => {
            if GetAncestor(hwnd, GA_ROOT) != hwnd {
                return;
            }
            if matches!(event, EVENT_OBJECT_SHOW | EVENT_OBJECT_NAMECHANGE)
                && !listed()
                && catalog::title(hwnd).is_none()
            {
                return;
            }
        }
    }
    let target = OWNER.with(Cell::get);
    if !target.is_null() {
        PostMessageW(target, CHANGED, event as usize, 0);
    }
}
struct Hooks {
    events: Vec<HWINEVENTHOOK>,
    location: HWINEVENTHOOK,
    thread: u32,
}
impl Hooks {
    unsafe fn start() -> Option<Self> {
        let mut hooks = Self {
            events: vec![],
            location: null_mut(),
            thread: 0,
        };
        for kind in [
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_MOVESIZEEND,
            EVENT_SYSTEM_MINIMIZESTART,
            EVENT_SYSTEM_MINIMIZEEND,
            EVENT_OBJECT_DESTROY,
            EVENT_OBJECT_SHOW,
            EVENT_OBJECT_HIDE,
            EVENT_OBJECT_NAMECHANGE,
            EVENT_OBJECT_CLOAKED,
            EVENT_OBJECT_UNCLOAKED,
        ] {
            let handle = SetWinEventHook(
                kind,
                kind,
                null_mut(),
                Some(changed),
                0,
                0,
                WINEVENT_SKIPOWNPROCESS,
            );
            if handle.is_null() {
                return None;
            }
            hooks.events.push(handle);
        }
        hooks.follow().then_some(hooks)
    }
    unsafe fn follow(&mut self) -> bool {
        // Avoid a system-wide hook on high-rate child movement.
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), null_mut());
        if self.thread == thread {
            return true;
        }
        self.thread = thread;
        if !self.location.is_null() {
            UnhookWinEvent(self.location);
            self.location = null_mut();
        }
        if thread == 0 {
            return true;
        }
        self.location = SetWinEventHook(
            EVENT_OBJECT_LOCATIONCHANGE,
            EVENT_OBJECT_LOCATIONCHANGE,
            null_mut(),
            Some(changed),
            0,
            thread,
            WINEVENT_SKIPOWNPROCESS,
        );
        !self.location.is_null()
    }
}
impl Drop for Hooks {
    fn drop(&mut self) {
        unsafe {
            for h in self.events.drain(..) {
                UnhookWinEvent(h);
            }
            if !self.location.is_null() {
                UnhookWinEvent(self.location);
            }
        }
    }
}

unsafe fn command(
    line: &str,
    bar: &mut appbar::Bar,
    preview: &mut thumbnail::Preview,
    notify: &Publisher,
) -> Value {
    let words: Vec<_> = line.split_ascii_whitespace().collect();
    let Some((verb, args)) = words.split_first() else {
        return Value::Null;
    };
    let ok = match *verb {
        "list" => return catalog::list(),
        "foreground" => return json!((GetForegroundWindow() as usize).to_string()),
        "front-frame" => return catalog::frame(),
        "trash-info" => return catalog::trash(),
        "lock" => LockWorkStation() != 0,
        "notifications11" => catalog::notifications(b'N' as u16),
        "notifications10" => catalog::notifications(b'A' as u16),
        "minimize-all" => catalog::minimize_all(),
        "bar" => bar.apply(args, notify),
        "toggle" => args
            .first()
            .and_then(|s| s.parse::<usize>().ok())
            .is_some_and(|hwnd| catalog::toggle(hwnd as HWND)),
        "unpreview" => {
            preview.clear();
            true
        }
        "preview" | "animate" => preview.request(args, *verb == "animate"),
        _ => false,
    };
    json!(ok)
}

pub fn serve(commands: &mpsc::Receiver<String>, notify: Publisher, thread_id: &AtomicU32) -> bool {
    let Ok(_sta) = Apartment::worker() else {
        return false;
    };
    // SAFETY: the entire loop runs on the thread that owns the HWND. RAII
    // drops previews, registration and hooks before destroying that HWND.
    unsafe {
        let Some(window) = Window::open() else {
            return false;
        };
        let hwnd = window.0;
        let mut hooks = Hooks::start();
        let mut bar = appbar::Bar::new(hwnd);
        let mut preview = thumbnail::Preview::new(hwnd);
        notify(json!({"event":if hooks.is_some(){"watching"}else{"unavailable"}}));
        let mut timer = false;
        let mut list = false;
        thread_id.store(GetCurrentThreadId(), Ordering::SeqCst);
        loop {
            loop {
                let line = match commands.try_recv() {
                    Ok(line) => line,
                    Err(mpsc::TryRecvError::Disconnected) => return true,
                    Err(mpsc::TryRecvError::Empty) => break,
                };
                notify(command(&line, &mut bar, &mut preview, &notify));
            }
            let mut msg = MSG::default();
            if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
                return true;
            }
            if msg.hwnd == hwnd {
                match msg.message {
                    CHANGED => {
                        let event = msg.wParam as u32;
                        if event == EVENT_SYSTEM_FOREGROUND
                            && hooks.as_mut().is_some_and(|h| !h.follow())
                        {
                            hooks = None;
                            notify(json!({"event":"unavailable"}));
                        }
                        list |= event != EVENT_OBJECT_LOCATIONCHANGE;
                        if !timer {
                            timer = SetTimer(hwnd, CHANGES, 75, None) != 0;
                        }
                    }
                    FLASH => notify(json!({"event":"flash","hwnd":msg.lParam.to_string()})),
                    DISPLAY_ON => notify(json!({"event":"screen-on"})),
                    EXPLORER => {
                        bar.remove();
                        SetTimer(hwnd, LAYOUT, 150, None);
                    }
                    WM_TIMER if msg.wParam == CHANGES => {
                        KillTimer(hwnd, CHANGES);
                        timer = false;
                        notify(
                            json!({"event":if std::mem::take(&mut list){"windows"}else{"frame"}}),
                        );
                    }
                    WM_TIMER if msg.wParam == LAYOUT => bar.place(&notify),
                    WM_TIMER if msg.wParam == ANIMATE => preview.tick(),
                    _ => {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            } else if !msg.hwnd.is_null() {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}
