//! Native input, coalesced pointer samples and OLE file offers.
use super::*;
use crate::ui::Input;
use std::time::Duration;
use windows::Win32::{
    Foundation::{HWND as Handle, POINTL},
    System::{
        Com::{IDataObject, DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL},
        Ole::{
            IDropTarget, IDropTarget_Impl, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop,
            DROPEFFECT,
        },
        SystemServices::MODIFIERKEYS_FLAGS,
    },
};
use windows_sys::Win32::System::Threading::*;
thread_local! {static MODAL:Cell<bool>=const{Cell::new(false)};}
pub fn modal(m: bool) {
    MODAL.set(m)
}
fn queue(r: Role, h: HWND, i: Input) {
    EVENTS.with(|q| {
        let mut q = q.borrow_mut();
        if matches!(i, Input::Move(..) | Input::Over(..)) {
            if let Some(Event::Input(role, hwnd, last)) = q.back_mut() {
                if r == *role
                    && h == *hwnd
                    && std::mem::discriminant(last) == std::mem::discriminant(&i)
                {
                    *last = i;
                    return;
                }
            }
        }
        q.push_back(Event::Input(r, h, i));
    });
}
pub unsafe fn route(h: HWND, r: Role, m: u32, p: usize, l: isize) -> Option<isize> {
    let mut pt = POINT {
        x: l as i16 as i32,
        y: (l >> 16) as i16 as i32,
    };
    if m == WM_MOUSEWHEEL {
        ScreenToClient(h, &mut pt);
    }
    let (x, y) = (pt.x, pt.y);
    let i = match m {
        WM_MOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as _,
                dwFlags: TME_LEAVE,
                hwndTrack: h,
                ..Default::default()
            };
            TrackMouseEvent(&mut t);
            Input::Move(x, y)
        }
        0x02a3 => Input::Leave,
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            SetCapture(h);
            Input::Down(x, y)
        }
        WM_LBUTTONUP => {
            // ReleaseCapture synchronously delivers WM_CAPTURECHANGED. Deliver
            // the genuine button-up first, so loss of capture can't eat a click.
            queue(r, h, Input::Up(x, y));
            if GetCapture() == h {
                ReleaseCapture();
            }
            return Some(0);
        }
        WM_RBUTTONUP => Input::Right(x, y),
        WM_MBUTTONUP => Input::Middle(x, y),
        WM_MOUSEWHEEL => Input::Wheel(x, y, (p >> 16) as i16 as i32),
        WM_KEYDOWN if p == 27 && matches!(r, Role::Quick | Role::Settings) => {
            send(Event::Close(r));
            return Some(0);
        }
        WM_CHAR => Input::Char(p as u16),
        WM_ACTIVATE if r == Role::Quick && (p & 65535) == 0 && !MODAL.get() => {
            let stamp = GetPropW(h, windows_sys::core::w!("LumaNativeFrame")) as u64;
            if stamp != 0 {
                send(Event::Blur(stamp));
            }
            return None;
        }
        WM_CAPTURECHANGED | WM_CANCELMODE => {
            queue(r, h, Input::CancelPress);
            // Let DefWindowProc release capture on WM_CANCELMODE.
            return None;
        }
        _ => return None,
    };
    queue(r, h, i);
    Some(0)
}
#[windows::core::implement(IDropTarget)]
struct Offer {
    hwnd: Handle,
    role: Role,
    files: Cell<bool>,
}
fn format() -> FORMATETC {
    FORMATETC {
        cfFormat: 15,
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as _,
        ..Default::default()
    }
}
impl Offer {
    fn over(&self, p: &POINTL, e: *mut DROPEFFECT, drop: Option<Vec<String>>) {
        unsafe {
            if e.is_null() {
                return;
            }
            // Never advertise MOVE: adding a Dock shortcut must leave the
            // source in Explorer. Some desktop launchers allow only LINK.
            let offered = (*e).0;
            (*e).0 = if !self.files.get() {
                0
            } else if self.role == Role::Dock && offered & 4 != 0 {
                4
            } else {
                offered & 1
            };
            if (*e).0 != 0 {
                let mut xy = POINT { x: p.x, y: p.y };
                ScreenToClient(self.hwnd.0, &mut xy);
                queue(
                    self.role,
                    self.hwnd.0,
                    match drop {
                        None => Input::Over(xy.x, xy.y),
                        Some(paths) => Input::Files(xy.x, xy.y, paths),
                    },
                );
            }
        }
    }
}
impl IDropTarget_Impl for Offer_Impl {
    fn DragEnter(
        &self,
        d: windows_core::Ref<IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        p: &POINTL,
        e: *mut DROPEFFECT,
    ) -> windows_core::Result<()> {
        self.files
            .set(unsafe { d.ok()?.QueryGetData(&format()).is_ok() });
        self.over(p, e, None);
        Ok(())
    }
    fn DragOver(
        &self,
        _: MODIFIERKEYS_FLAGS,
        p: &POINTL,
        e: *mut DROPEFFECT,
    ) -> windows_core::Result<()> {
        self.over(p, e, None);
        Ok(())
    }
    fn DragLeave(&self) -> windows_core::Result<()> {
        self.files.set(false);
        queue(self.role, self.hwnd.0, Input::Out);
        Ok(())
    }
    fn Drop(
        &self,
        d: windows_core::Ref<IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        p: &POINTL,
        e: *mut DROPEFFECT,
    ) -> windows_core::Result<()> {
        let mut paths = vec![];
        if self.files.get() {
            unsafe {
                if let Ok(mut data) = d.ok()?.GetData(&format()) {
                    let h = data.u.hGlobal.0;
                    let count = DragQueryFileW(h, u32::MAX, null_mut(), 0);
                    for n in 0..count.min(200) {
                        let len = DragQueryFileW(h, n, null_mut(), 0);
                        if len == 0 || len > 32767 {
                            continue;
                        }
                        let mut s = vec![0u16; len as usize + 1];
                        if DragQueryFileW(h, n, s.as_mut_ptr(), len + 1) == len {
                            paths.push(text(&s));
                        }
                    }
                    ReleaseStgMedium(&mut data);
                }
            }
        }
        if paths.is_empty() {
            self.files.set(false);
            queue(self.role, self.hwnd.0, Input::Out);
        }
        self.over(p, e, Some(paths));
        self.files.set(false);
        Ok(())
    }
}
pub fn target(h: HWND, r: Role) -> IDropTarget {
    Offer {
        hwnd: Handle(h),
        role: r,
        files: Cell::new(false),
    }
    .into()
}
pub fn register(h: HWND, r: Role) -> Result<()> {
    if r != Role::Settings {
        unsafe { RegisterDragDrop(Handle(h), &target(h, r))? }
    }
    Ok(())
}
pub fn unregister(h: HWND) {
    unsafe {
        let _ = RevokeDragDrop(Handle(h));
    }
}
pub struct FrameClock(HANDLE);
impl Default for FrameClock {
    fn default() -> Self {
        Self(unsafe {
            CreateWaitableTimerExW(
                null(),
                null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS,
            )
        })
    }
}
impl Drop for FrameClock {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}
impl FrameClock {
    pub unsafe fn wait(&self, t: Duration) {
        if t.is_zero() {
            return;
        }
        if t < Duration::from_millis(36) && !self.0.is_null() {
            let when = -(t.as_nanos() as i64 / 100).max(1);
            if SetWaitableTimer(self.0, &when, 0, None, null(), 0) != 0 {
                MsgWaitForMultipleObjectsEx(1, &self.0, 50, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                return;
            }
        }
        MsgWaitForMultipleObjectsEx(
            0,
            null(),
            t.as_millis().clamp(1, 10000) as u32,
            QS_ALLINPUT,
            MWMO_INPUTAVAILABLE,
        );
    }
}
