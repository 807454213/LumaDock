use super::*;
use std::time::Duration;
use windows_sys::core::w;
use windows_sys::Win32::System::Power::{
    SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED,
};

const CLASS: *const u16 = w!("LumaDock.RenderHost");
const SHELL: *const u16 = w!("LumaDock.Shell");
thread_local! {static RESTART:Cell<u32>=const{Cell::new(0)};}

unsafe extern "system" fn window_proc(hwnd: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let role = match GetWindowLongPtrW(hwnd, GWLP_USERDATA) {
        1 => Some(Role::Dock),
        2 => Some(Role::Finder),
        3 => Some(Role::Quick),
        4 => Some(Role::Settings),
        _ => None,
    };
    if let Some(role) = role {
        if let Some(result) = input::route(hwnd, role, m, w, l) {
            return result;
        }
        match m {
            // Keep Quick active until Finder resolves the click on button-up.
            // DefWindowProc can activate this same-thread window even with
            // WS_EX_NOACTIVATE, causing a premature Blur before button-down.
            WM_MOUSEACTIVATE
                if role == Role::Finder
                    && matches!((l as u32) >> 16, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK) =>
            {
                return MA_NOACTIVATE as LRESULT;
            }
            WM_CLOSE => {
                send(Event::Close(role));
                return 0;
            }
            WM_ACTIVATE if role == Role::Settings && (w & 0xffff) != 0 => {
                send(Event::FocusSettings)
            }
            WM_DPICHANGED => {
                if role == Role::Settings && l != 0 {
                    let r = &*(l as *const RECT);
                    SetWindowPos(
                        hwnd,
                        null_mut(),
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        SWP_NOACTIVATE | SWP_NOZORDER,
                    );
                }
                send(Event::Display(true));
            }
            WM_GETMINMAXINFO if role == Role::Settings => {
                let info = &mut *(l as *mut MINMAXINFO);
                let dpi = GetDpiForWindow(hwnd).max(96) as i32;
                info.ptMinTrackSize = POINT {
                    x: 560 * dpi / 96,
                    y: 480 * dpi / 96,
                };
                return 0;
            }
            WM_ERASEBKGND => return 1,
            _ => {}
        }
    } else if GetWindowLongPtrW(hwnd, GWLP_USERDATA) == 5 {
        if m != 0 && m == RESTART.with(Cell::get) {
            send(Event::TrayRestart);
            return 0;
        }
        match m {
            SHOW => send(Event::Preferences),
            WM_CLOSE => {
                send(Event::Quit);
                return 0;
            }
            WM_HOTKEY => send(Event::Hotkey(w)),
            WM_DISPLAYCHANGE => send(Event::Display(true)),
            WM_SETTINGCHANGE if w == SPI_SETWORKAREA as usize => send(Event::Display(false)),
            WM_TIMECHANGE => send(Event::ClockChanged),
            WM_WTSSESSION_CHANGE if w == 7 => send(Event::SessionLocked(true)),
            WM_WTSSESSION_CHANGE if w == 8 => {
                send(Event::SessionLocked(false));
                send(Event::Resume);
            }
            WM_POWERBROADCAST if w == PBT_APMPOWERSTATUSCHANGE as usize => {
                send(Event::PowerChanged)
            }
            WM_POWERBROADCAST if matches!(w, 7 | 18) => send(Event::Resume),
            WM_DEVICECHANGE if w == 0x0007 => send(Event::Display(true)),
            TRAY => match l as u32 {
                WM_LBUTTONUP => send(Event::Preferences),
                WM_RBUTTONUP => send(Event::Menu),
                NIN_BALLOONUSERCLICK => send(Event::Update),
                _ => {}
            },
            _ => {}
        }
    }
    DefWindowProcW(hwnd, m, w, l)
}

pub fn activate_previous() -> bool {
    unsafe {
        let hwnd = FindWindowW(SHELL, null());
        !hwnd.is_null() && PostMessageW(hwnd, SHOW, 0, 0) != 0
    }
}

/// Process enumeration supplies only the executable basename. Do not use it
/// as an identity for audio writes (multiple apps can have the same name).
fn find_process(mut accept: impl FnMut(u32, &[u16]) -> bool) -> bool {
    use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut p = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snapshot, &mut p);
        let mut found = false;
        while ok != 0 {
            if accept(p.th32ProcessID, &p.szExeFile) {
                found = true;
                break;
            }
            ok = Process32NextW(snapshot, &mut p);
        }
        CloseHandle(snapshot);
        found
    }
}

pub(crate) fn process_label(pid: u32) -> Option<String> {
    let mut result = None;
    find_process(|id, exe| {
        if id != pid {
            return false;
        }
        result = Path::new(&text(exe))
            .file_stem()
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string_lossy().into_owned());
        true
    });
    result
}

/// Electron has no native.lock. Avoid running two AppBars/updaters on the
/// same profile when a user tries a portable migration in a new directory.
pub fn older_instance() -> bool {
    use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    unsafe {
        let mut current = 0;
        let myself = std::process::id();
        if ProcessIdToSessionId(myself, &mut current) == 0 {
            return false;
        }
        find_process(|id, exe| {
            let mut session = 0;
            id != myself
                && text(exe).eq_ignore_ascii_case("lumadock.exe")
                && ProcessIdToSessionId(id, &mut session) != 0
                && session == current
        })
    }
}

#[test]
fn process_label_uses_the_basename_without_opening_the_process() {
    let exe = std::env::current_exe().unwrap();
    let actual = process_label(std::process::id()).unwrap();
    assert!(actual.eq_ignore_ascii_case(&exe.file_stem().unwrap().to_string_lossy()));
    assert!(process_label(u32::MAX).is_none());
}

pub fn show_error(title: &str, message: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(message).as_ptr(),
            wide(title).as_ptr(),
            MB_OK | MB_ICONERROR | MB_TOPMOST,
        );
    }
}

unsafe fn window(role: Option<Role>, ico: HICON, r: Rect) -> Result<HWND> {
    let h = GetModuleHandleW(null());
    let normal = role == Some(Role::Settings);
    let flags = if role.is_none() {
        WS_EX_TOOLWINDOW
    } else if normal {
        WS_EX_APPWINDOW | WS_EX_LAYERED
    } else {
        WS_EX_TOPMOST
            | WS_EX_TOOLWINDOW
            | WS_EX_LAYERED
            | if role == Some(Role::Quick) {
                0
            } else {
                WS_EX_NOACTIVATE
            }
    };
    let style = WS_POPUP;
    let class = if role.is_some() { CLASS } else { SHELL };
    let name = if normal {
        w!("Luma Dock · 设置")
    } else {
        w!("Luma Dock")
    };
    let hwnd = CreateWindowExW(
        flags,
        class,
        name,
        style,
        r.x as i32,
        r.y as i32,
        r.width as i32,
        r.height as i32,
        null_mut(),
        null_mut(),
        h,
        null(),
    );
    if hwnd.is_null() {
        return Err(last_error());
    }
    let tag = match role {
        Some(Role::Dock) => 1,
        Some(Role::Finder) => 2,
        Some(Role::Quick) => 3,
        Some(Role::Settings) => 4,
        None => 5,
    };
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, tag);
    if normal {
        SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, ico as isize);
    }
    Ok(hwnd)
}

pub struct Surface {
    pub source: Source,
    pub hwnd: HWND,
    pub bounds: Rect,
    pub visible: bool,
    pub ui: crate::ui::View,
    clip: Option<[i32; 4]>,
}
impl Surface {
    // A native title-bar drag and WM_DPICHANGED both move the real HWND.
    // Using the creation rect in UpdateLayeredWindow would move it right back.
    pub fn settings_metrics(&mut self) -> f32 {
        unsafe {
            let mut r = RECT::default();
            if IsIconic(self.hwnd) == 0
                && GetWindowRect(self.hwnd, &mut r) != 0
                && r.right > r.left
                && r.bottom > r.top
            {
                self.bounds = Rect::new(
                    r.left as _,
                    r.top as _,
                    (r.right - r.left) as _,
                    (r.bottom - r.top) as _,
                );
            }
            GetDpiForWindow(self.hwnd).max(96) as f32 / 96.
        }
    }

    pub fn position(&mut self, r: Rect) {
        if r == self.bounds {
            return;
        }
        self.bounds = r;
        unsafe {
            SetWindowPos(
                self.hwnd,
                null_mut(),
                r.x.round() as i32,
                r.y.round() as i32,
                r.width.round().max(1.) as i32,
                r.height.round().max(1.) as i32,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER,
            );
        }
    }
    pub fn hit_region(&mut self, r: Rect, s: f64) {
        let bounds = [
            (r.x * s).floor() as i32,
            (r.y * s).floor() as i32,
            (r.right() * s).ceil() as i32,
            (r.bottom() * s).ceil() as i32,
        ];
        if Some(bounds) == self.clip {
            return;
        }
        unsafe {
            let h = CreateRectRgn(bounds[0], bounds[1], bounds[2], bounds[3]);
            if !h.is_null() {
                if SetWindowRgn(self.hwnd, h, 1) == 0 {
                    DeleteObject(h);
                } else {
                    self.clip = Some(bounds);
                }
            }
        }
    }
    pub fn has_capture(&self) -> bool {
        self.visible && unsafe { GetCapture() == self.hwnd }
    }
    pub fn active(&self) -> bool {
        self.visible && unsafe { GetActiveWindow() == self.hwnd && IsIconic(self.hwnd) == 0 }
    }
    pub fn show(&mut self, focus: bool) -> Result<()> {
        if !self.visible {
            unsafe {
                ShowWindow(self.hwnd, if focus { SW_SHOW } else { SW_SHOWNOACTIVATE });
            }
            self.visible = true;
        }
        if focus {
            unsafe {
                if IsIconic(self.hwnd) != 0 {
                    ShowWindow(self.hwnd, SW_RESTORE);
                }
                SetForegroundWindow(self.hwnd);
                SetFocus(self.hwnd);
            }
        }
        Ok(())
    }
    /// Fullscreen browsers can move above topmost windows. Only repair the
    /// order when the same foreground window still covers this bar.
    pub fn keep_above(&self, foreground: usize) {
        if foreground == 0 || !self.visible {
            return;
        }
        unsafe {
            if GetForegroundWindow() as usize != foreground {
                return;
            }
            let mut above = self.hwnd;
            for _ in 0..64 {
                above = GetWindow(above, GW_HWNDPREV);
                if above.is_null() {
                    break;
                }
                if above as usize == foreground {
                    SetWindowPos(
                        self.hwnd,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                    );
                    break;
                }
            }
        }
    }
    pub fn hide(&mut self) {
        if self.visible {
            unsafe {
                ShowWindow(self.hwnd, SW_HIDE);
            }
            self.visible = false;
        }
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        input::unregister(self.hwnd);
        unsafe {
            DestroyWindow(self.hwnd);
        }
    }
}

pub struct Windows {
    pub shell: HWND,
    pub windows: HashMap<Role, Surface>,
    clock: input::FrameClock,
    next_id: u64,
    icon: HICON,
    tray_added: bool,
    hotkey: bool,
    awake: bool,
}
impl Windows {
    pub fn new() -> Result<Self> {
        unsafe {
            let bytes = include_bytes!("../../../luma.png");
            let icon = CreateIconFromResourceEx(
                bytes.as_ptr(),
                bytes.len() as u32,
                1,
                0x30000,
                32,
                32,
                LR_DEFAULTCOLOR,
            );
            let module = GetModuleHandleW(null());
            for class in [SHELL, CLASS] {
                let wc = WNDCLASSW {
                    style: CS_DBLCLKS,
                    lpfnWndProc: Some(window_proc),
                    hInstance: module,
                    hIcon: icon,
                    hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                    lpszClassName: class,
                    ..Default::default()
                };
                if RegisterClassW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                    return Err(last_error());
                }
            }
            let shell = window(None, icon, Rect::new(0., 0., 1., 1.))?;
            WTSRegisterSessionNotification(shell, NOTIFY_FOR_THIS_SESSION);
            RESTART.with(|v| v.set(RegisterWindowMessageW(w!("TaskbarCreated"))));
            Ok(Self {
                shell,
                clock: input::FrameClock::default(),
                windows: HashMap::new(),
                next_id: 0,
                icon,
                tray_added: false,
                hotkey: false,
                awake: false,
            })
        }
    }
    pub fn open(
        &mut self,
        role: Role,
        bounds: Rect,
        section: Option<&str>,
    ) -> Result<&mut Surface> {
        if let std::collections::hash_map::Entry::Vacant(e) = self.windows.entry(role) {
            self.next_id += 1;
            let source = Source {
                role,
                generation: self.next_id,
            };
            let hwnd = unsafe { window(Some(role), self.icon, bounds)? };

            let surface = Surface {
                source,
                hwnd,
                bounds,
                ui: crate::ui::View::new(source, section),
                visible: false,
                clip: None,
            };
            input::register(hwnd, role)?;
            e.insert(surface);
        }
        Ok(self.windows.get_mut(&role).unwrap())
    }
    pub fn satellite(&mut self, bounds: Rect) -> Result<Surface> {
        self.next_id += 1;
        let source = Source {
            role: Role::Dock,
            generation: self.next_id,
        };
        let hwnd = unsafe { window(Some(Role::Dock), self.icon, bounds)? };
        let surface = Surface {
            source,
            hwnd,
            bounds,
            ui: crate::ui::View::new(source, None),
            visible: false,
            clip: None,
        };
        input::register(hwnd, Role::Dock)?;
        Ok(surface)
    }
    pub fn current(&self, s: Source) -> bool {
        self.windows.get(&s.role).is_some_and(|w| w.source == s)
    }
    pub fn hwnd(&self, r: Role) -> HWND {
        self.windows.get(&r).map_or(self.shell, |w| w.hwnd)
    }
    pub fn send(&self, r: Role, msg: &Value) {
        if let Some(w) = self.windows.get(&r) {
            send(Event::Notice(w.source, msg.clone()));
        }
    }
    pub fn modal(&self, modal: bool) {
        input::modal(modal);
    }
    pub fn tray(&mut self, tooltip: &str, balloon: Option<(&str, &str)>) -> bool {
        unsafe {
            let mut data = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.shell,
                uID: 1,
                uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
                uCallbackMessage: TRAY,
                hIcon: self.icon,
                ..Default::default()
            };
            let fill = |dst: &mut [u16], value: &str| {
                let n = dst.len() - 1;
                for (a, b) in dst.iter_mut().take(n).zip(value.encode_utf16()) {
                    *a = b;
                }
            };
            fill(&mut data.szTip, tooltip);
            if let Some((title, detail)) = balloon {
                data.uFlags |= NIF_INFO;
                data.dwInfoFlags = NIIF_INFO | NIIF_RESPECT_QUIET_TIME;
                fill(&mut data.szInfoTitle, title);
                fill(&mut data.szInfo, detail);
            }
            if self.tray_added && Shell_NotifyIconW(NIM_MODIFY, &data) != 0 {
                return true;
            }
            self.tray_added = Shell_NotifyIconW(NIM_ADD, &data) != 0;
            self.tray_added
        }
    }
    pub fn toolkey(&self, id: i32, letter: u8, on: bool) -> bool {
        unsafe {
            UnregisterHotKey(self.shell, id);
            !on || RegisterHotKey(
                self.shell,
                id,
                MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                letter as u32,
            ) != 0
        }
    }
    pub fn shortcut(&mut self, name: &str) -> Option<String> {
        unsafe {
            if self.hotkey {
                UnregisterHotKey(self.shell, 1);
                self.hotkey = false;
            }
            let (mods, key) = match name {
                "Ctrl+Alt+E" => (MOD_CONTROL | MOD_ALT, b'E' as u32),
                "Ctrl+Alt+F" => (MOD_CONTROL | MOD_ALT, b'F' as u32),
                "Ctrl+Shift+F12" => (MOD_CONTROL | MOD_SHIFT, VK_F12 as u32),
                _ => return None,
            };
            self.hotkey = RegisterHotKey(self.shell, 1, mods | MOD_NOREPEAT, key) != 0;
            self.hotkey.then(|| name.into())
        }
    }
    pub fn set_awake(&mut self, on: bool) -> bool {
        let mask = if on {
            ES_CONTINUOUS | ES_DISPLAY_REQUIRED
        } else {
            ES_CONTINUOUS
        };
        if unsafe { SetThreadExecutionState(mask) } != 0 {
            self.awake = on;
        }
        self.awake
    }
    pub fn pump(&self, timeout: Duration) {
        unsafe {
            if EVENTS.with(|q| q.borrow().is_empty()) {
                self.clock.wait(timeout);
            }
            let mut msg = MSG::default();
            for _ in 0..128 {
                if PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) == 0 {
                    break;
                }
                if msg.message == WM_QUIT {
                    send(Event::Quit);
                    break;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}
impl Drop for Windows {
    fn drop(&mut self) {
        self.windows.clear();
        self.shortcut("off");
        if self.awake {
            self.set_awake(false);
        }
        unsafe {
            if self.tray_added {
                let data = NOTIFYICONDATAW {
                    cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: self.shell,
                    uID: 1,
                    ..Default::default()
                };
                Shell_NotifyIconW(NIM_DELETE, &data);
            }
            WTSUnRegisterSessionNotification(self.shell);
            DestroyWindow(self.shell);
            if !self.icon.is_null() {
                DestroyIcon(self.icon);
            }
        }
    }
}
