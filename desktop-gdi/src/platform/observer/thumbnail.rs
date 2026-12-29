//! Native DWM thumbnails use a click-through popup. Animation is advanced
//! by a short-lived timer on the observer thread, never a busy loop on the UI.
use super::*;
use std::time::Instant;

struct Thumbnail {
    window: HWND,
    handle: isize,
}
impl Thumbnail {
    unsafe fn create(source: HWND, owner: HWND) -> Option<Self> {
        let window = create_window(owner, true);
        if window.is_null() {
            return None;
        }
        let mut view = Self { window, handle: 0 };
        (DwmRegisterThumbnail(window, source, &mut view.handle) == 0).then_some(view)
    }
    unsafe fn blit(&self, x: i32, y: i32, w: i32, h: i32) -> bool {
        if w <= 0 || h <= 0 {
            return false;
        }
        let p = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_OPACITY | DWM_TNP_VISIBLE,
            rcDestination: RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: h,
            },
            opacity: 255,
            fVisible: 1,
            ..Default::default()
        };
        if DwmUpdateThumbnailProperties(self.handle, &p) != 0 {
            return false;
        }
        SetWindowPos(
            self.window,
            HWND_TOPMOST,
            x,
            y,
            w,
            h,
            SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
        ) != 0
    }
}
impl Drop for Thumbnail {
    fn drop(&mut self) {
        unsafe {
            if self.handle != 0 {
                DwmUnregisterThumbnail(self.handle);
            }
            DestroyWindow(self.window);
        }
    }
}
struct Motion {
    start: Instant,
    source: RECT,
    point: POINT,
}
impl Motion {
    fn bounds(&self, fraction: f64) -> (i32, i32, i32, i32) {
        let (r, point) = (self.source, self.point);
        let w = (r.right - r.left) as f64;
        let h = (r.bottom - r.top) as f64;
        let end = (20. / w.max(h)).min(1.);
        let t = fraction * fraction * (3. - 2. * fraction);
        let scale = 1. - t * (1. - end);
        let x = (r.left as f64 * (1. - t) + (point.x as f64 - w * end * 0.5) * t).round() as i32;
        let y = (r.top as f64 * (1. - t) + (point.y as f64 - h * end * 0.5) * t).round() as i32;
        (
            x,
            y,
            (w * scale).round().max(1.) as i32,
            (h * scale).round().max(1.) as i32,
        )
    }
}
pub(super) struct Preview {
    hwnd: HWND,
    thumb: Option<Thumbnail>,
    others: Vec<Thumbnail>,
    motion: Option<Motion>,
}
impl Preview {
    pub fn new(hwnd: HWND) -> Self {
        Self {
            hwnd,
            thumb: None,
            others: Vec::new(),
            motion: None,
        }
    }
    pub unsafe fn clear(&mut self) {
        KillTimer(self.hwnd, ANIMATE);
        self.motion = None;
        self.thumb = None;
        self.others.clear();
    }
    pub unsafe fn present(
        &mut self,
        source: HWND,
        owner: HWND,
        point: POINT,
        w: i32,
        h: i32,
    ) -> bool {
        if !(1..=16384).contains(&w)
            || !(1..=16384).contains(&h)
            || catalog::title(source).is_none()
        {
            return false;
        }
        let Some(thumb) = Thumbnail::create(source, owner) else {
            return false;
        };
        let mut size = SIZE::default();
        if DwmQueryThumbnailSourceSize(thumb.handle, &mut size) != 0 || size.cx <= 0 || size.cy <= 0
        {
            return false;
        }
        let k = (w as f64 / size.cx as f64).min(h as f64 / size.cy as f64);
        let width = (size.cx as f64 * k).round().max(1.) as i32;
        let height = (size.cy as f64 * k).round().max(1.) as i32;
        if !thumb.blit(
            point.x + (w - width) / 2,
            point.y + (h - height) / 2,
            width,
            height,
        ) {
            return false;
        }
        if let Some(prev) = self.thumb.replace(thumb) {
            self.others.push(prev);
        }
        true
    }
    pub unsafe fn animate(&mut self, source: HWND, point: POINT) -> bool {
        self.clear();
        if catalog::title(source).is_none() {
            return false;
        }
        let mut r = RECT::default();
        if source != GetForegroundWindow()
            || IsIconic(source) != 0
            || GetWindowRect(source, &mut r) == 0
            || r.right <= r.left
            || r.bottom <= r.top
        {
            return catalog::toggle(source);
        }
        let Some(thumb) = Thumbnail::create(source, null_mut()) else {
            return catalog::toggle(source);
        };
        if !thumb.blit(r.left, r.top, r.right - r.left, r.bottom - r.top)
            || source != GetForegroundWindow()
            || IsIconic(source) != 0
        {
            return catalog::toggle(source);
        }
        if ShowWindowAsync(source, SW_MINIMIZE) == 0 {
            return catalog::toggle(source);
        }
        if SetTimer(self.hwnd, ANIMATE, 10, None) != 0 {
            self.thumb = Some(thumb);
            self.motion = Some(Motion {
                start: Instant::now(),
                source: r,
                point,
            });
        }
        true
    }
    pub unsafe fn tick(&mut self) {
        if let (Some(m), Some(t)) = (&self.motion, &self.thumb) {
            let u = m.start.elapsed().as_secs_f64() / 0.22;
            if u < 1. {
                let (x, y, w, h) = m.bounds(u);
                if t.blit(x, y, w, h) {
                    return;
                }
            }
            self.clear();
        }
    }
    pub unsafe fn request(&mut self, args: &[&str], animate: bool) -> bool {
        let [source, owner, x, y, rest @ ..] = args else {
            return false;
        };
        let (Ok(s), Ok(o), Ok(x), Ok(y)) = (
            source.parse::<usize>(),
            owner.parse::<usize>(),
            x.parse(),
            y.parse(),
        ) else {
            return false;
        };
        let (source, owner) = (s as HWND, o as HWND);
        let mut point = POINT { x, y };
        let mut pid = 0;
        if source == owner
            || GetWindowThreadProcessId(owner, &mut pid) == 0
            || pid != std::process::id()
            || IsWindowVisible(owner) == 0
            || IsIconic(owner) != 0
            || ClientToScreen(owner, &mut point) == 0
        {
            return animate && catalog::toggle(source);
        }
        if animate {
            return self.animate(source, point);
        }
        let [width, height, extra @ ..] = rest else {
            return false;
        };
        if extra.first() != Some(&"more") {
            self.clear()
        }
        if self.others.len() >= 3 || self.motion.is_some() {
            return false;
        }
        let (Ok(w), Ok(h)) = (width.parse(), height.parse()) else {
            return false;
        };
        self.present(source, owner, point, w, h)
    }
}
impl Drop for Preview {
    fn drop(&mut self) {
        unsafe { self.clear() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn minimizes_to_the_clicked_slot_on_a_negative_monitor() {
        let preview = Motion {
            start: Instant::now(),
            source: RECT {
                left: -1920,
                top: 30,
                right: -320,
                bottom: 830,
            },
            point: POINT { x: -600, y: 1030 },
        };
        assert_eq!(preview.bounds(0.), (-1920, 30, 1600, 800));
        assert_eq!(preview.bounds(1.), (-610, 1025, 20, 10));
    }
}
