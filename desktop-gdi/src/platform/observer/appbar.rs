//! The hidden observer window is the shell AppBar owner. Never reserve an
//! area until an explicit command arrives, including in isolated UI tests.
use super::*;

#[derive(Default, Clone, Copy)]
struct Position {
    token: u32,
    x: i32,
    y: i32,
    height: i32,
}
pub(super) struct Bar {
    data: APPBARDATA,
    registered: bool,
    last: Option<RECT>,
    position: Option<Position>,
}
impl Bar {
    pub fn new(hwnd: HWND) -> Self {
        Self {
            data: APPBARDATA {
                cbSize: size_of::<APPBARDATA>() as u32,
                hWnd: hwnd,
                uCallbackMessage: BAR_EVENT,
                uEdge: ABE_TOP,
                ..Default::default()
            },
            registered: false,
            last: None,
            position: None,
        }
    }
    pub unsafe fn remove(&mut self) {
        self.last = None;
        if std::mem::take(&mut self.registered) {
            SHAppBarMessage(ABM_REMOVE, &mut self.data);
        }
    }
    unsafe fn release(&mut self) {
        self.position = None;
        KillTimer(self.data.hWnd, LAYOUT);
        self.remove();
    }
    pub unsafe fn apply(&mut self, args: &[&str], notify: &Publisher) -> bool {
        if args == ["off"] {
            self.release();
            return true;
        }
        let [token, x, y, height] = args else {
            return false;
        };
        let (Ok(token), Ok(x), Ok(y), Ok(height)) =
            (token.parse(), x.parse(), y.parse(), height.parse())
        else {
            return false;
        };
        if !(1..=512).contains(&height) {
            return false;
        }
        if self.position.is_some_and(|p| (p.x, p.y) != (x, y)) {
            self.release();
        }
        self.position = Some(Position {
            token,
            x,
            y,
            height,
        });
        self.last = None;
        self.place(notify);
        self.registered
    }
    pub unsafe fn place(&mut self, notify: &Publisher) {
        KillTimer(self.data.hWnd, LAYOUT);
        let Some(Position {
            token,
            x,
            y,
            height,
        }) = self.position
        else {
            return;
        };
        if !self.registered {
            self.registered = SHAppBarMessage(ABM_NEW, &mut self.data) != 0;
        }
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        if self.registered && GetMonitorInfoW(monitor, &mut info) != 0 {
            self.data.rc = info.rcMonitor;
            SHAppBarMessage(ABM_QUERYPOS, &mut self.data);
            self.data.rc.bottom = self.data.rc.top + height;
            // ABM_SETPOS causes another ABN_POSCHANGED, even for an equal area.
            if self.last.is_some_and(|r| catalog::equal(r, self.data.rc)) {
                return;
            }
            if SHAppBarMessage(ABM_SETPOS, &mut self.data) != 0 {
                let r = self.data.rc;
                self.last = Some(r);
                let (width, height) = (r.right - r.left, r.bottom - r.top);
                SetWindowPos(
                    self.data.hWnd,
                    null_mut(),
                    r.left,
                    r.top,
                    width,
                    height,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
                notify(
                    json!({"event":"bar","token":token,"x":r.left,"y":r.top,"width":width,"height":height}),
                );
                return;
            }
        }
        self.release();
        notify(json!({"event":"bar","token":token,"failed":true}));
    }
}
impl Drop for Bar {
    fn drop(&mut self) {
        unsafe {
            self.release();
        }
    }
}
