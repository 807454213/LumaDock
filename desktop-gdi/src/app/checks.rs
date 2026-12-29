use super::*;
use crate::{
    platform::input,
    ui::Input,
    verify::{Check, Step},
};
use windows::Win32::{
    Foundation::POINTL,
    System::{Ole::DROPEFFECT, SystemServices::MODIFIERKEYS_FLAGS},
};
use Role::{Dock as DockRole, Finder, Quick};
impl App {
    pub(super) fn verify(&mut self, c: &mut Check) -> Result<()> {
        if let Some(start) = c.measuring {
            let w = self
                .shell
                .windows
                .get_mut(&c.trace_role)
                .ok_or("no renderer")?;
            if w.ui.frames != c.last_frame {
                c.last_frame = w.ui.frames;
                c.frames.push(start.elapsed().as_secs_f64() * 1000.);
                c.paint.push(w.ui.paint_ms);
            }
            if c.trace_role == Finder && !crate::switch("--island-benchmark") {
                w.ui.trace_frame();
            }
        }
        if let Some(e) = &mut c.edge {
            e.observe([
                self.shell.windows.get(&Finder).is_some_and(|w| w.visible),
                self.shell
                    .windows
                    .get(&DockRole)
                    .is_some_and(|w| w.visible && !w.ui.hits.is_empty()),
            ]);
        }
        if Instant::now() < c.next {
            return Ok(());
        }
        let Some(step) = c.queue.pop_front() else {
            return Err("missing test step".into());
        };
        let start = Instant::now();
        let find = |role, id: &str| -> Result<(i32, i32)> {
            let w = self
                .shell
                .windows
                .get(&role)
                .ok_or_else(|| format!("missing {role:?} {id}"))?;
            let hit =
                w.ui.hits
                    .iter()
                    .find(|t| t.id == id || (id == "island-time" && t.id == "calendar"))
                    .ok_or_else(|| {
                        format!(
                            "missing {role:?} {id}: {:?}",
                            w.ui.hits.iter().map(|h| &h.id).collect::<Vec<_>>()
                        )
                    })?;
            let sc = self.desktop.screen.scale as f32;
            Ok(((hit.r.cx() * sc) as i32, (hit.r.cy() * sc) as i32))
        };
        match step {
            Step::Tools(stage) => {
                let settings = Role::Settings;
                let evidence = c.dir.join("regressions.txt");
                let record = |passed: bool| -> Result<()> {
                    writeln!(
                        fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(&evidence)?,
                        "{stage} {passed}"
                    )?;
                    Ok(())
                };
                match stage {
                    "press-song" => {
                        let (x, y) = find(Finder, "island-song")?;
                        let w = self.shell.windows.get_mut(&Finder).unwrap();
                        w.ui.input(Input::Down(x, y), w.hwnd);
                        c.song_press = Some((x, y));
                    }
                    "release-song" => {
                        let (x, y) = c.song_press.take().ok_or("missing press")?;
                        let w = self.shell.windows.get_mut(&Finder).unwrap();
                        w.ui.input(Input::Up(x, y), w.hwnd);
                    }
                    "seed-volume" => {
                        self.ui.devices["volume"] = json!(66);
                        self.mark(Finder);
                    }
                    "probe-volume" | "probe-alert" => {
                        let w = &self.shell.windows[&Finder];
                        record(
                            w.ui.song_target()
                                && find(
                                    Finder,
                                    if stage == "probe-alert" {
                                        "island-message"
                                    } else {
                                        "island-activity"
                                    },
                                )
                                .is_ok(),
                        )?;
                    }
                    "probe-floating" => {
                        let w = &self.shell.windows[&Finder];
                        let (x, y) = find(Finder, "island-message")?;
                        record(
                            w.ui.canvas.sample_alpha(3, y) == 0
                                && w.ui.canvas.sample_alpha(x, y) > 0,
                        )?;
                    }
                    "probe-mode" => {
                        let m = self.screens.others[0].monitor.clone();
                        let visible = self.screens.others[0].window.visible;
                        self.store.set(|cfg| {
                            cfg.prefs["multiDock"] = json!(false);
                            cfg.prefs["followDock"] = json!(true);
                        })?;
                        self.place_monitors(vec![m])?;
                        record(visible && !self.screens.others[0].window.visible)?;
                        self.change(&json!({"followDock":false,"screenFilter":false}))?;
                    }
                    "probe-scene" => {
                        let dir = self.paths.profile.join("scenes");
                        fs::create_dir_all(&dir)?;
                        fs::write(dir.join("previous.json"), b"{}")?;
                        for invalid in [
                            b"{".as_slice(),
                            br#"{"prefs":{"size":999},"pins":[]}"#,
                            br#"{"prefs":{},"pins":[]}"#,
                            br#"{"prefs":{"size":48},"pins":[{"path":"relative.exe"}]}"#,
                        ] {
                            fs::write(dir.join("0.json"), invalid)?;
                            let rejected = self.apply_scene(1, &Value::Null).is_err();
                            record(rejected && fs::read(dir.join("previous.json"))? == b"{}")?;
                        }
                    }
                    "probe-leave" => {
                        self.open_panel(Mode::Shelf, 330., panel::Origin::Bar)?;
                        self.open_panel(Mode::Folders, 265., panel::Origin::Preview)?;
                        let frame = self.ui.panel.as_ref().unwrap().frame;
                        self.file_hover(Quick, &json!(true));
                        assert!(self.begin_folder_drop());
                        self.file_hover(Quick, &json!(false));
                        self.end_folder_drop(frame);
                    }
                    "probe-preview" => record(self.ui.is(Mode::Shelf))?,
                    "probe-finish" => {
                        let rows = fs::read_to_string(&evidence)?;
                        if rows.lines().ne([
                            "probe-volume true",
                            "probe-alert true",
                            "probe-floating true",
                            "probe-mode true",
                            "probe-scene true",
                            "probe-scene true",
                            "probe-scene true",
                            "probe-scene true",
                            "probe-preview true",
                        ]) {
                            return Err(format!("upgrade regression: {rows}").into());
                        }
                    }
                    "settings" => {
                        if !self.store.on("dragWake") {
                            return Err("new pref missing".into());
                        }
                    }
                    "search" => {
                        let w = self.shell.windows.get_mut(&settings).unwrap();
                        for u in "日历".encode_utf16() {
                            w.ui.input(Input::Char(u), w.hwnd);
                        }
                    }
                    "results" => {
                        find(settings, "result-0")?;
                    }
                    "shelf" => {
                        let a = c.dir.join("样图.png");
                        fs::write(&a, include_bytes!("../../../luma.png"))?;
                        let b = c.dir.join("项目说明.txt");
                        fs::write(&b, "记录")?;
                        self.shelf_add(vec![
                            a.to_string_lossy().into_owned(),
                            b.to_string_lossy().into_owned(),
                        ]);
                    }
                    "peek" => {
                        let w = self.shell.windows.get_mut(&Quick).unwrap();
                        w.ui.input(Input::Char(32), w.hwnd);
                    }
                    "peek-check" => {
                        find(Quick, "peek-dismiss")?;
                    }
                    "windows" => {
                        let path = self.store.pins[0].path.clone();
                        use windows_sys::Win32::UI::WindowsAndMessaging::*;
                        self.desktop.windows.clear();
                        for (i, label) in ["项目文档", "图片素材"].into_iter().enumerate() {
                            let h = unsafe {
                                CreateWindowExW(
                                    WS_EX_APPWINDOW,
                                    windows_sys::core::w!("STATIC"),
                                    platform::wide(label).as_ptr(),
                                    WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                                    60 + 480 * i as i32,
                                    200,
                                    420,
                                    260,
                                    std::ptr::null_mut(),
                                    std::ptr::null_mut(),
                                    std::ptr::null_mut(),
                                    std::ptr::null(),
                                )
                            };
                            if h.is_null() {
                                return Err("test window unavailable".into());
                            }
                            self.desktop.windows.push(json!({"hwnd":(h as usize).to_string(),"pid":42,"path":path,"title":label}));
                        }
                        self.rebuild();
                    }
                    "thumbs" => {
                        find(DockRole, "tip:0:1:close")?;
                        if self
                            .actions
                            .events
                            .iter()
                            .filter(|x| x.as_str() == "preview:true")
                            .count()
                            < 2
                        {
                            return Err("DWM thumbnails not registered".into());
                        }
                        let (x, y) = find(DockRole, "app:0")?;
                        let w = self.shell.windows.get_mut(&DockRole).unwrap();
                        w.ui.input(Input::Wheel(x, y, -120), w.hwnd);
                    }
                    "drag" => {
                        if !self.actions.events.contains(&format!(
                            "raise:{}",
                            string(&self.desktop.windows[1]["hwnd"])
                        )) {
                            return Err("wheel cycle missing".into());
                        }
                        let (x, y) = find(DockRole, "app:0")?;
                        let id = string(&self.desktop.windows[1]["hwnd"]).parse::<usize>()?;
                        unsafe {
                            windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(id as _);
                        }
                        self.desktop.windows.truncate(1);
                        self.rebuild();
                        let w = self.shell.windows.get_mut(&DockRole).unwrap();
                        w.ui.input(Input::Over(x, y), w.hwnd);
                    }
                    "drag-check" => {
                        let w = self.shell.windows.get_mut(&DockRole).unwrap();
                        w.ui.input(Input::Out, w.hwnd);
                        if !self.actions.events.contains(&format!(
                            "raise:{}",
                            string(&self.desktop.windows[0]["hwnd"])
                        )) {
                            return Err("drag wake missing".into());
                        }
                    }
                    "scenes" => {
                        self.apply_scene(81, &Value::Null)?;
                        if !self.plus.focus
                            || !self.ui.timer.active()
                            || self.ui.timer.seconds != 1500
                        {
                            return Err("focus timer".into());
                        }
                        self.countdown("reset");
                        if self.plus.focus {
                            return Err("focus restore".into());
                        }
                        let initial = self.store.prefs["size"].clone();
                        self.apply_scene(2, &Value::Null)?;
                        self.change(&json!({"size":60}))?;
                        self.apply_scene(1, &Value::Null)?;
                        if self.store.prefs["size"] != initial {
                            return Err("scene restore".into());
                        }
                        let value: Value = serde_json::from_slice(&fs::read(
                            self.paths.profile.join("scenes/previous.json"),
                        )?)?;
                        if value["prefs"]["size"] != 60 {
                            return Err("scene recovery missing".into());
                        }
                    }
                    "battery" => {
                        self.change(&json!({"lowBattery":true}))?;
                        let rows = [
                            json!({"id":"fixture-buds","connected":true,"name":"Buds","battery":80,"levels":{"left":12,"right":83}}),
                        ];
                        self.observe_accessories(&rows, true);
                        if self.ui.accessory["battery"] != 12 || self.ui.accessory["low"] != true {
                            return Err("missing low battery alert".into());
                        }
                    }
                    "secondary" => {
                        let mut m = self.desktop.screen.clone();
                        m.id = "negative-dpi".into();
                        m.primary = false;
                        m.scale = 1.5;
                        m.bounds = Rect::new(-1920., -200., 1920., 1200.);
                        m.available = Rect::new(-1920., -200., 1920., 1160.);
                        self.change(&json!({"multiDock":true,"screenFilter":true}))?;
                        let mut sample = self.ui.snapshot(Role::Dock, &self.store);
                        screens::filter(&mut sample, &m);
                        if sample["items"][0]["wins"]
                            .as_array()
                            .is_some_and(|w| !w.is_empty())
                        {
                            return Err("secondary window filter mismatch".into());
                        }
                        self.store.set(|cfg| {
                            cfg.extra
                                .insert("monitorZoom".into(), json!({"negative-dpi":120}));
                        })?;
                        let mut prefs = self.store.prefs.clone();
                        screens::appearance(&mut prefs, &self.store, &m);
                        if prefs["zoom"] != 1.2 {
                            return Err("secondary zoom mismatch".into());
                        }
                        self.place_monitors(vec![m])?;
                        self.paint_extra(true)?;
                    }
                    "secondary-check" => {
                        let extra = self.screens.others.first().ok_or("no secondary surface")?;
                        if !extra.window.visible
                            || extra.window.bounds.x >= 0.
                            || extra.window.bounds != extra.monitor.px(extra.geo.rect())
                            || !extra.window.ui.hits.iter().any(|h| h.id == "app:0")
                        {
                            return Err("scaled secondary dock geometry".into());
                        }
                        extra
                            .window
                            .ui
                            .canvas
                            .capture(&c.dir.join("secondary.png"))?;
                        let src = extra.window.source;
                        self.secondary_message(
                            src,
                            json!({"cmd":"menu","arg":self.store.pins[0].path,"seq":8888}),
                        )?;
                        if self.screens.origin != Some(src) {
                            return Err("secondary menu uses the wrong screen".into());
                        }
                        self.change(&json!({"followDock":true}))?;
                        if self.store.on("multiDock") {
                            return Err("exclusive modes failed".into());
                        }
                        self.change(&json!({"followDock":false,"screenFilter":false}))?;
                    }
                    "compact-ui" => {
                        let w = self.shell.windows.get_mut(&settings).unwrap();
                        w.position(crate::model::geometry::Rect::new(20., 20., 560., 480.));
                        w.ui.input(Input::Wheel(283, 330, 1800), w.hwnd);
                    }
                    "patterns" => {
                        use windows_sys::Win32::UI::WindowsAndMessaging::*;
                        let id = string(&self.desktop.windows[0]["hwnd"]).parse::<usize>()?;
                        unsafe {
                            DestroyWindow(id as _);
                        }
                        self.desktop.windows.clear();
                        self.rebuild();
                        let w = self.shell.windows.get_mut(&settings).unwrap();
                        w.ui.input(Input::Wheel(285, 335, -1780), w.hwnd);
                    }
                    "alerts" => {
                        self.show_message("微信", None, false);
                        self.show_message("微信", None, false);
                    }
                    "alert-check" => {
                        if self.ui.message["count"] != 2 {
                            return Err("coalescing failed".into());
                        }
                    }
                    "floating" => {
                        self.change(&json!({"islandFloat":true}))?;
                        self.test_frame(false, true, false);
                        self.show_message("QQ", None, false);
                    }
                    "privacy" => {
                        if !self.shell.windows[&Finder].visible || !self.desktop.tucked {
                            return Err("floating message not visible".into());
                        }
                        self.session_locked(true);
                        if !self.ui.message.is_null() {
                            return Err("lock did not clear".into());
                        }
                        self.session_locked(false);
                        self.test_frame(false, false, false);
                    }
                    "copy" => {
                        let dest = c.dir.join("copy-target");
                        fs::create_dir_all(&dest)?;
                        let f = self.store.shelf_paths[1].clone();
                        let folder = dest.to_string_lossy().into_owned();
                        std::thread::spawn(move || {
                            platform::shell::copy_here(&[f], &folder).is_ok()
                        })
                        .join()
                        .map_err(|_| "copy worker")?
                        .then_some(())
                        .ok_or("copy failed")?;
                        if fs::read(dest.join("项目说明.txt"))?
                            != fs::read(&self.store.shelf_paths[1])?
                        {
                            return Err("copy mismatch".into());
                        }
                    }
                    "invalid" => {
                        self.shelf_add(vec![c
                            .dir
                            .join("missing.pdf")
                            .to_string_lossy()
                            .into_owned()]);
                        self.open_panel(Mode::Shelf, 400., panel::Origin::Bar)?;
                        let w = &self.shell.windows[&Quick];
                        self.drag(
                            Reply {
                                source: w.source,
                                frame: self.ui.panel.as_ref().unwrap().frame,
                                seq: 0,
                            },
                            self.store.shelf_paths.clone(),
                        );
                    }
                    "download-link" => {
                        self.change(&json!({"downloadLink":true}))?;
                        fs::write(c.dir.join("downloads/sample.txt.part"), [1; 128])?;
                    }
                    "download-done" => {
                        fs::rename(
                            c.dir.join("downloads/sample.txt.part"),
                            c.dir.join("downloads/sample.txt"),
                        )?;
                    }
                    "interrupt" => {
                        self.ui.devices["volume"] = json!(13);
                        self.mark(Finder);
                    }
                    "download-check" => {
                        if !self
                            .store
                            .shelf_paths
                            .iter()
                            .any(|p| p.ends_with("sample.txt"))
                        {
                            return Err("download link missing".into());
                        }
                    }
                    "invalid-check" => {
                        if self.actions.dragging
                            || self
                                .actions
                                .events
                                .iter()
                                .any(|e| e.starts_with("shelf:drag:"))
                        {
                            return Err("partial transfer".into());
                        }
                    }
                    _ => return Err("unknown test case".into()),
                }
            }
            Step::Recovery(stage) => {
                use windows_sys::Win32::UI::WindowsAndMessaging::*;
                let settings = Role::Settings;
                let w = &self.shell.windows[&settings];
                match stage {
                    "move" => {
                        let x = w.bounds.x as i32 + 25;
                        fs::write(c.dir.join("expected-x"), x.to_string())?;
                        if unsafe {
                            SetWindowPos(
                                w.hwnd,
                                std::ptr::null_mut(),
                                x,
                                w.bounds.y as i32,
                                0,
                                0,
                                SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
                            )
                        } == 0
                        {
                            return Err(platform::last_error());
                        }
                        self.mark(settings);
                    }
                    "capture" => {
                        let mut r = windows_sys::Win32::Foundation::RECT::default();
                        if unsafe { GetWindowRect(w.hwnd, &mut r) } == 0 {
                            return Err(platform::last_error());
                        }
                        fs::write(c.dir.join("actual-x"), r.left.to_string())?;
                        let (x, y) = find(Finder, "island-time")?;
                        let other = w.hwnd;
                        let f = self.shell.windows.get_mut(&Finder).unwrap();
                        f.ui.input(Input::Down(x, y), f.hwnd);
                        if !f.ui.has_press() {
                            return Err("test press missing".into());
                        }
                        unsafe {
                            SendMessageW(f.hwnd, WM_CAPTURECHANGED, 0, other as isize);
                        }
                    }
                    "lost" => {
                        fs::write(
                            c.dir.join("stuck"),
                            self.shell.windows[&Finder].ui.has_press().to_string(),
                        )?;
                    }
                    "paint" => {
                        // Model a transient invalid surface, then restore valid physical bounds.
                        let dock = self.shell.windows.get_mut(&DockRole).unwrap();
                        c.last_frame = dock.ui.frames;
                        dock.bounds.width = 0.;
                        self.mark(DockRole);
                    }
                    "restore" => {
                        let r = self.desktop.screen.px(self.ui.dock.rect());
                        self.shell.windows.get_mut(&DockRole).unwrap().bounds = r;
                    }
                    "check" => {
                        if fs::read(c.dir.join("expected-x"))? != fs::read(c.dir.join("actual-x"))?
                            || fs::read(c.dir.join("stuck"))? != b"false"
                            || self.shell.windows[&DockRole].ui.frames <= c.last_frame
                        {
                            return Err("position, capture or paint did not recover".into());
                        }
                    }
                    _ => return Err("unknown recovery step".into()),
                }
            }
            Step::Phase(k) => fs::write(c.dir.join("phase"), k)?,
            Step::Wait(ms) => c.next = delayed(ms),
            Step::Start => {
                c.measuring = Some(Instant::now());
                c.last_frame = self.shell.windows[&c.trace_role].ui.frames;
            }
            Step::Stop => {
                c.measuring = None;
                if c.frames.len() < 35 || c.changed < 5 {
                    return Err("incomplete drag trace".into());
                }
            }
            Step::Capture(r, i) => self.shell.windows[&r]
                .ui
                .canvas
                .capture(&c.dir.join(format!("frame-{i:03}.png")))?,
            Step::Shot(r, name) => self
                .shell
                .windows
                .get(&r)
                .ok_or_else(|| format!("missing {name}"))?
                .ui
                .canvas
                .capture(&c.dir.join(format!("{name}.png")))?,
            Step::Hover(r, k) => {
                if c.measuring.is_some() && r == Finder {
                    c.changed += 1;
                }
                let (x, y) = find(r, k)?;
                let w = self.shell.windows.get_mut(&r).unwrap();
                w.ui.input(Input::Move(x, y), w.hwnd);
            }
            Step::BarClick(k) => {
                // Exercise the Win32 activation decision before delivering the click.
                // Direct View::input() clicks skip this step and cannot catch focus loss.
                use windows_sys::Win32::UI::WindowsAndMessaging::*;
                let bar = &self.shell.windows[&Finder];
                let (x, y) = if k == "blank" {
                    let scale = self.desktop.screen.scale as f32;
                    let y = bar.bounds.height as i32 / 2;
                    let x = (2..bar.bounds.width as i32 - 2)
                        .find(|&x| {
                            !bar.ui
                                .hits
                                .iter()
                                .any(|hit| hit.r.has(x as f32 / scale, y as f32 / scale))
                        })
                        .ok_or("missing bar gap")?;
                    (x, y)
                } else {
                    find(Finder, k)?
                };
                unsafe {
                    let h = bar.hwnd;
                    let response = SendMessageW(
                        h,
                        WM_MOUSEACTIVATE,
                        h as usize,
                        ((WM_LBUTTONDOWN << 16) | HTCLIENT) as isize,
                    );
                    if response != MA_NOACTIVATE as isize {
                        return Err(format!("Finder activation {response} on {k}").into());
                    }
                    let pt = ((y << 16) | x) as isize;
                    SendMessageW(h, WM_LBUTTONDOWN, 1, pt);
                    SendMessageW(h, WM_LBUTTONUP, 0, pt);
                }
            }
            Step::Click(r, k) => {
                let (x, y) = if k == "first-display" {
                    find(
                        r,
                        &format!("display-{}", string(&self.ui.displays[0]["id"])),
                    )?
                } else {
                    find(r, k)?
                };
                let w = self.shell.windows.get_mut(&r).unwrap();
                if k == "island-time" {
                    c.click = Some(start);
                }
                for i in [Input::Move(x, y), Input::Down(x, y), Input::Up(x, y)] {
                    w.ui.input(i, w.hwnd);
                }
            }
            Step::Sweep(i) => {
                let w = self.shell.windows.get_mut(&DockRole).ok_or("no Dock")?;
                let a = w.ui.hits.first().ok_or("no apps")?.r;
                let b = w.ui.hits.last().ok_or("no tools")?.r;
                let scale = self.desktop.screen.scale as f32;
                let f = 0.5 - 0.49 * (i as f32 * std::f32::consts::TAU / 120.).cos();
                let x = (a.cx() + (b.cx() - a.cx()) * f) * scale;
                let y = (a.cy() + (b.cy() - a.cy()) * f) * scale;
                w.ui.input(Input::Move(x as i32, y as i32), w.hwnd);
                c.changed += 1;
            }
            Step::Move(i) => {
                let (x, y) = find(DockRole, &format!("app:{i}"))?;
                let w = self.shell.windows.get_mut(&DockRole).unwrap();
                w.ui.input(Input::Move(x, y), w.hwnd);
            }
            Step::DockDrag(from, to) => {
                let (x, y) = find(DockRole, from)?;
                let (u, v) = find(DockRole, to)?;
                let w = self.shell.windows.get_mut(&DockRole).unwrap();
                for input in [Input::Down(x, y), Input::Move(u, v)] {
                    w.ui.input(input, w.hwnd);
                }
            }
            Step::DockRelease(id) => {
                let (x, y) = find(DockRole, id)?;
                let w = self.shell.windows.get_mut(&DockRole).unwrap();
                w.ui.input(Input::Up(x, y), w.hwnd);
                w.ui.input(Input::Leave, w.hwnd);
            }
            Step::DockOffer(role, id, kind) => {
                let (x, y) = find(role, id)?;
                let w = &self.shell.windows[&role];
                let pos = POINTL {
                    x: w.bounds.x as i32 + x,
                    y: w.bounds.y as i32 + y,
                };
                let path = if kind == "link" {
                    let path = c.dir.join("字符映射表.lnk");
                    if !path.exists() {
                        use windows::{
                            core::{Interface, PCWSTR},
                            Win32::{
                                System::Com::*,
                                UI::Shell::{IShellLinkW, ShellLink},
                            },
                        };
                        let wide = |p: &std::path::Path| {
                            p.to_string_lossy()
                                .encode_utf16()
                                .chain([0])
                                .collect::<Vec<_>>()
                        };
                        let app = std::path::PathBuf::from(
                            std::env::var_os("SystemRoot").ok_or("no Windows")?,
                        )
                        .join("System32/charmap.exe");
                        unsafe {
                            let link: IShellLinkW =
                                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                            link.SetPath(PCWSTR(wide(&app).as_ptr()))?;
                            link.cast::<IPersistFile>()?
                                .Save(PCWSTR(wide(&path).as_ptr()), true)?;
                        }
                    }
                    path
                } else {
                    let path = c.dir.join("项目资料");
                    fs::create_dir_all(&path)?;
                    path
                };
                // The verification driver runs on the initialized OLE UI thread.
                let obj = unsafe { platform::shell::data(&[path.to_string_lossy().into_owned()])? };
                let target = input::target(w.hwnd, role);
                let mut effect = DROPEFFECT(if kind == "link" { 4 } else { 1 });
                unsafe {
                    target.DragEnter(&obj, MODIFIERKEYS_FLAGS(1), pos, &mut effect)?;
                    target.Drop(&obj, MODIFIERKEYS_FLAGS(0), pos, &mut effect)?;
                }
                if effect.0 == 0 || effect.0 & 2 != 0 || !path.exists() {
                    return Err("invalid Dock drop effect".into());
                }
            }
            Step::Edge(name, expected) => c.edge.as_mut().unwrap().begin(name, expected),
            Step::TopEdge => self.pointer_at(300., 0.),
            Step::MonitorRefresh => {
                let current = self.desktop.screen.clone();
                let mut fallback = current.clone();
                fallback.id.push_str("-fallback");
                self.select_screen(vec![fallback]);
                self.tick_pointer();
                self.select_screen(vec![current]);
                self.tick_pointer();
            }
            Step::DockRim => {
                let g = self.ui.dock;
                let m = &self.desktop.screen;
                let left = self.store.text("position") == "left";
                let (x, y) = g.slot(0, left);
                if g.side {
                    self.pointer_at(
                        if left {
                            0.
                        } else {
                            (m.bounds.width - 1.) / m.scale
                        },
                        g.y + y,
                    );
                } else {
                    self.pointer_at(g.x + x, (m.bounds.height - 1.) / m.scale);
                }
            }
            Step::DockCalendar => {
                self.open_panel(Mode::Calendar, 400., panel::Origin::Dock(None))?
            }
            Step::NoAutoHide => {
                self.change(&json!({"hide":false}))?;
            }
            Step::FrameWindow(full) => {
                let v = platform::observer::fixture_frame(self.desktop.screen.bounds, full)?;
                self.update_frame(&v);
                self.tick_pointer();
            }
            Step::MissingFrame => {
                self.update_frame(&Value::Null);
                self.tick_pointer();
            }
            Step::DockPointer(action @ ("draft" | "apply")) => {
                let (x, y) = find(Role::Settings, "dockInset")?;
                let w = self.shell.windows.get_mut(&Role::Settings).unwrap();
                if action == "draft" {
                    w.ui.input(Input::Down(x - 28, y), w.hwnd);
                    w.ui.input(Input::Move(x, y), w.hwnd);
                } else {
                    w.ui.input(Input::Up(x, y), w.hwnd);
                }
            }
            Step::DockPointer("leave") => {
                let w = self.shell.windows.get_mut(&DockRole).unwrap();
                w.ui.input(Input::Leave, w.hwnd);
                self.pointer_at(-800., -800.);
            }
            Step::DockPointer("enable") => {
                self.change(&json!({"hide":true}))?;
            }
            Step::DockPointer("away") => self.pointer_at(-800., -800.),
            Step::DockPointer(target) => {
                let g = self.ui.dock;
                let left = self.store.text("position") == "left";
                let (mut x, mut y) = g.slot(0, left);
                let (axis, depth) = if g.side {
                    (&mut y, &mut x)
                } else {
                    (&mut x, &mut y)
                };
                match target {
                    "edge" | "quick-edge" => *depth = if left { 1. } else { g.depth - 1. },
                    "icon" => (),
                    "margin" => *axis = 4.,
                    "above" => *depth = g.depth / 2.,
                    _ => return Err("unknown dock pointer target".into()),
                }
                let scale = self.desktop.screen.scale;
                let hwnd = self.shell.windows[&DockRole].hwnd;
                let mv = Input::Move((x * scale) as i32, (y * scale) as i32);
                self.event(Event::Input(DockRole, hwnd, mv))?;
                if target == "quick-edge" {
                    self.pointer_at(-800., -800.);
                } else {
                    self.pointer_at(g.x + x, g.y + y);
                }
            }
            Step::Drag(id, offset) => {
                let (x, y) = find(Finder, id)?;
                let w = &self.shell.windows[&Finder];
                let pos = POINTL {
                    x: x + w.bounds.x as i32 + offset,
                    y: y + w.bounds.y as i32,
                };
                let mut effect = DROPEFFECT(1);
                let key = MODIFIERKEYS_FLAGS(1);
                unsafe {
                    if c.drag.is_none() {
                        let dir = c.dir.join("示例项目");
                        fs::create_dir_all(&dir)?;
                        let obj = platform::shell::data(&[dir.to_string_lossy().into_owned()])?;
                        let target = input::target(w.hwnd, Finder);
                        target.DragEnter(&obj, key, pos, &mut effect)?;
                        c.drag = Some((target, obj));
                    } else {
                        let t = Instant::now();
                        c.drag
                            .as_ref()
                            .ok_or("missing drag")?
                            .0
                            .DragOver(key, pos, &mut effect)?;
                        c.max_ole = c.max_ole.max(t.elapsed().as_secs_f64() * 1000.);
                    }
                }
                if effect.0 == 0 {
                    return Err("OLE refused offered directory".into());
                }
                if w.ui.offer_id() != id {
                    c.changed += 1;
                }
            }
            Step::EnterPopup => {
                let (target, obj) = c.drag.as_mut().ok_or("no OLE offer")?;
                let w = self.shell.windows.get(&Quick).ok_or("missing popup")?;
                let pos = POINTL {
                    x: (w.bounds.x + w.bounds.width / 2.) as i32,
                    y: (w.bounds.y + w.bounds.height / 2.) as i32,
                };
                let mut effect = DROPEFFECT(1);
                unsafe {
                    target.DragLeave()?;
                    *target = input::target(w.hwnd, Quick);
                    target.DragEnter(&*obj, MODIFIERKEYS_FLAGS(1), pos, &mut effect)?;
                }
                if effect.0 != 1 {
                    return Err("popup refused copy".into());
                }
            }
            Step::Leave(drop) => {
                let (target, obj) = c.drag.take().ok_or("no OLE offer")?;
                unsafe {
                    if drop {
                        let id = if self.ui.is(Mode::Folders) {
                            "folders"
                        } else {
                            "shelf"
                        };
                        let (x, y) = find(Finder, id)?;
                        let b = self.shell.windows[&Finder].bounds;
                        let mut e = DROPEFFECT(1);
                        target.Drop(
                            &obj,
                            MODIFIERKEYS_FLAGS(1),
                            POINTL {
                                x: b.x as i32 + x,
                                y: b.y as i32 + y,
                            },
                            &mut e,
                        )?;
                    } else {
                        target.DragLeave()?;
                    }
                }
            }
            Step::Page(k) => self.open_panel(Mode::parse(k).unwrap(), 400., panel::Origin::Bar)?,
            Step::Settings => self.preferences(None)?,
            Step::Close => self.close_panel(),
            Step::Hidden(flag) => self.test_fullscreen(flag),
            Step::BarFrame(full, maximized, other) => self.test_frame(full, maximized, other),
            Step::PercentTrack => {
                self.ui.media["percent"] = json!(true);
                self.ui.media["position"] = json!(42.678901);
                self.ui.media["seekMax"] = json!(100);
                self.mark(Quick);
            }
            Step::Weather => self.seed_weather_check()?,
            // Tests never use live HTTP. No cached response exercises the
            // same failed-request path as a network outage.
            Step::WeatherOffline => self.weather = Default::default(),
            Step::Text(text) => {
                let w = self
                    .shell
                    .windows
                    .get_mut(&Quick)
                    .ok_or("missing calendar")?;
                for c in text.encode_utf16() {
                    w.ui.input(Input::Char(c), w.hwnd);
                }
            }
            Step::ReminderDue => {
                let at = self
                    .store
                    .calendar_reminders
                    .first()
                    .ok_or("no reminder")?
                    .at;
                self.check_reminders(at - 1);
                if !self.ui.reminder_alert.is_empty() {
                    return Err("early reminder".into());
                }
                // Bring the isolated appointment forward; let the actual app timer fire.
                let now = epoch_ms() as i64;
                self.store
                    .set(|cfg| cfg.calendar_reminders[0].at = now + 1000)?;
                self.check_reminders(now);
            }
            Step::RecheckDue => {
                if self.ui.reminder_alert.is_empty() {
                    return Err("deadline did not fire".into());
                }
                self.check_reminders(epoch_ms() as i64);
            }
            Step::Query => {
                let w = self
                    .shell
                    .windows
                    .get_mut(&Quick)
                    .ok_or("missing calendar")?;
                for c in "杭州".encode_utf16() {
                    w.ui.input(Input::Char(c), w.hwnd);
                }
            }
            Step::Scroll(delta) => {
                let w = self.shell.windows.get_mut(&Quick).ok_or("missing panel")?;
                w.ui.input(Input::Wheel(150, 235, delta), w.hwnd);
            }
            Step::Island(action) => {
                let part = c.dir.join("downloads/fixture.crdownload");
                match action {
                    "press" | "up" | "forward" | "back" | "drop" => {
                        let (x, y) = find(Finder, "island-time")?;
                        let w = self.shell.windows.get_mut(&Finder).unwrap();
                        let input = match action {
                            "press" => Input::Down(x, y),
                            "up" => Input::Up(x, y),
                            "drop" => Input::Files(
                                x,
                                y,
                                vec![c.dir.join("fixture.bin").to_string_lossy().to_string()],
                            ),
                            _ => Input::Wheel(x, y, if action == "forward" { -120 } else { 120 }),
                        };
                        w.ui.input(input, w.hwnd);
                    }
                    "unplug" | "plug" => self
                        .shell
                        .windows
                        .get_mut(&Finder)
                        .unwrap()
                        .ui
                        .test_supply(action == "plug"),
                    "ocean" => {
                        self.change(&json!({"theme":"sea","matchIsland":true}))?;
                    }
                    "locked" => {
                        self.session_locked(true);
                        self.show_message("QQ", None, true);
                        self.session_locked(false);
                        if self.ui.message.is_object() {
                            return Err("alert during lock".into());
                        }
                    }
                    "alert" => {
                        self.show_message(
                            "微信",
                            Some(("示例联系人".into(), "这段文字应当被隐藏".into())),
                            false,
                        );
                        if self.ui.message["title"] != "" || self.ui.message["body"] != "" {
                            return Err("private preview leaked".into());
                        }
                        let id = self.ui.message["id"].as_u64();
                        self.show_message("微信", None, true);
                        if id.is_none() || id != self.ui.message["id"].as_u64() {
                            return Err("duplicate flash".into());
                        }
                    }
                    "alert-preview" => {
                        if !self
                            .actions
                            .events
                            .iter()
                            .any(|s| s.starts_with("notifications"))
                        {
                            return Err("missing notifications fallback".into());
                        }
                        self.change(&json!({"islandPreview":true}))?;
                        self.show_message(
                            "Outlook",
                            Some((
                                "项目日程".into(),
                                "明天下午三点在会议室碰面，一起看看新设计的交互细节。".into(),
                            )),
                            false,
                        );
                    }
                    "alert-qq" => {
                        self.change(
                            &json!({"theme":"pearl","islandTheme":"pearl","islandPreview":false}),
                        )?;
                        self.show_message("QQ", None, true);
                    }
                    "cleared"
                        if self.ui.message.is_null() && find(Finder, "island-message").is_err() => {
                    }
                    "alerts-off" => {
                        self.change(&json!({"islandAlerts":false}))?;
                        self.show_message("微信", None, false);
                        if self.ui.message.is_object() {
                            return Err("alerts still on".into());
                        }
                    }
                    "mock-shutdown" => {
                        self.ui.deadline = epoch_ms() + 28 * 60000;
                        self.mark(Finder);
                    }
                    "buds" => {
                        self.observe_accessories(&[], false);
                        self.observe_accessories(&[json!({"id":"fixture-buds","name":"Xiaomi Buds 6","battery":76,"deviceIcon":"headphones","connected":true})],false);
                    }
                    "block-watch" => {
                        self.change(&json!({"clockStatus":false}))?;
                        let downloads = c.dir.join("downloads");
                        if downloads.is_dir() {
                            fs::rename(&downloads, c.dir.join("previous-downloads"))?;
                        }
                        fs::File::create_new(&downloads)?;
                        self.change(&json!({"clockStatus":true,"centerClock":true}))?;
                    }
                    "unblock-watch" => {
                        if !self.timers.contains_key(&Timer::RetryDownloads) {
                            return Err("missing retry after unavailable Downloads".into());
                        }
                        fs::rename(c.dir.join("downloads"), c.dir.join("blocked-downloads"))?;
                        fs::create_dir(c.dir.join("downloads"))?;
                    }
                    "file" => {
                        fs::File::create_new(&part)?.set_len(26_214_400)?;
                    }
                    "finish" => fs::rename(&part, c.dir.join("fixture.bin"))?,
                    "finished" if self.ui.download.is_none() => (),
                    "music" if find(Finder, "island-song").is_ok() => (),
                    "download"
                        if self.ui.download == Some((1, 26_214_400))
                            && self.shell.windows[&Finder].ui.island_target("download") => {}
                    key if key != "download"
                        && self.shell.windows[&Finder].ui.island_target(key) => {}
                    _ => {
                        return Err(format!(
                            "island target {action} absent, download {:?}",
                            self.ui.download
                        )
                        .into())
                    }
                }
            }
            Step::Music => {
                self.store.set(|v| {
                    v.prefs["islandMusic"] = json!(true);
                    v.prefs["clockStatus"] = json!(true);
                    v.prefs["centerClock"] = json!(true);
                })?;
                self.ui.media = json!({"source":"fixture.exe","title":"Nightfall","artist":"Luma","album":"Northern Lights","playing":true,"previous":true,"next":true,"pause":true,"seek":true,"seekMax":268,"position":96,"duration":268});
                self.mark(Finder);
            }
            Step::Check(k) => {
                let w = self.shell.windows.get(&Quick);
                let valid = match k {
                    "link-pinned" => {
                        self.store.pins.len() == 7
                            && self.store.pins[6]
                                .target()
                                .to_lowercase()
                                .ends_with("charmap.exe")
                    }
                    "sorted" => {
                        self.ui.items.len() == 7 && self.store.pins[1].path.ends_with("calc.exe")
                    }
                    "pair" => self.ui.items[1]["members"]
                        .as_array()
                        .is_some_and(|m| m.len() == 2),
                    "four" => {
                        self.ui.items.len() == 4
                            && self.store.pins.len() == 7
                            && self.ui.items[1]["members"]
                                .as_array()
                                .is_some_and(|m| m.len() == 4)
                    }
                    "five" => self.store.pins.len() == 8 && find(Quick, "member:4").is_ok(),
                    "renamed" => {
                        self.ui.items[1]["name"] == "效率工具"
                            && model::Config::parse(&fs::read(c.dir.join("dock.json"))?)?.pins
                                == self.store.pins
                    }
                    "extracted" => self.ui.items.len() == 5 && find(Quick, "member:4").is_err(),
                    "member-open" => self.actions.events.iter().any(|e| e == "group:open"),
                    "ungrouped" => {
                        self.ui.panel.is_none()
                            && self.ui.items.len() == 8
                            && self.store.pins.iter().all(|p| p.group_id.is_none())
                            && c.dir.join("字符映射表.lnk").is_file()
                            && c.dir.join("项目资料").is_dir()
                    }
                    "dawn" => self.store.text("theme") == "dawn",
                    "boot" => {
                        [Finder, DockRole].iter().all(|k| {
                            self.shell.windows.get(k).is_some_and(|w| {
                                w.visible && w.ui.frames > 0 && !w.ui.hits.is_empty()
                            })
                        }) && self.shell.windows.len() == 2
                    }
                    "settings-open" => self
                        .shell
                        .windows
                        .get(&Role::Settings)
                        .is_some_and(|w| w.visible && w.ui.frames > 0),
                    "settings-closed" => !self.shell.windows.contains_key(&Role::Settings),
                    "direct-battery" => {
                        self.ui
                            .panel
                            .as_ref()
                            .is_some_and(|p| p.mode == Mode::Battery && !p.from_center)
                            && w.is_some_and(|q| q.visible)
                    }
                    "shelf-preview" => {
                        self.ui
                            .panel
                            .as_ref()
                            .is_some_and(|p| p.preview && p.mode == Mode::Shelf)
                            && w.is_some_and(|q| q.visible && !q.active() && q.ui.hits.len() > 1)
                    }
                    "shelf-kept" => {
                        self.ui
                            .panel
                            .as_ref()
                            .is_some_and(|p| !p.preview && p.mode == Mode::Shelf)
                            && w.is_some_and(|q| q.visible && q.ui.hits.len() > 1)
                    }
                    "preview" => self
                        .ui
                        .panel
                        .as_ref()
                        .is_some_and(|p| p.preview && p.mode == Mode::Folders),
                    "bt-manual" | "bt-restored" => w.is_some_and(|q| {
                        q.ui.has_device_override(if k == "bt-manual" {
                            Some("watch")
                        } else {
                            None
                        })
                    }),
                    "expanded" | "compact" => {
                        self.ui.panel.as_ref().is_some_and(|p| {
                            p.mode == Mode::Media && p.expanded == (k == "expanded")
                        }) && w
                            .is_some_and(|w| w.visible && w.ui.hits.iter().any(|h| h.id == "seek"))
                    }
                    "same-display" | "same-theme" => {
                        let selected = if k == "same-display" {
                            self.store.prefs["display"] == self.ui.displays[0]["id"]
                        } else {
                            self.store.prefs["theme"] == "pearl"
                        };
                        selected && self.shell.windows[&Role::Settings].ui.quiet_settings()
                    }
                    "weather-failed" => find(Quick, "weather-retry").is_ok(),
                    "weather-recovered" => {
                        w.is_some_and(|q| q.ui.weather_ready())
                            && find(Quick, "weather-retry").is_err()
                    }
                    "weather-detail" => {
                        w.is_some_and(|v| v.ui.content_fits())
                            && find(Quick, "query").is_err()
                            && find(Quick, "close").is_ok()
                            && find(Quick, "week").is_ok()
                            && find(Quick, "source").is_ok()
                    }
                    "hourly-visible" => {
                        w.is_some_and(|v| v.ui.content_fits())
                            && find(Quick, "hourly").is_err()
                            && [
                                "period-0", "period-3", "week", "close", "source", "chart-0",
                                "chart-23",
                            ]
                            .iter()
                            .all(|id| find(Quick, id).is_ok())
                    }
                    "hourly-midnight" => {
                        find(Quick, "hour-row-0").is_ok() && find(Quick, "hour-row-5").is_ok()
                    }
                    "hourly-night" => {
                        find(Quick, "hour-row-23").is_ok() && find(Quick, "hour-row-18").is_ok()
                    }
                    "hourly-afternoon" => {
                        find(Quick, "hour-row-12").is_ok() && find(Quick, "hour-row-17").is_ok()
                    }
                    "calendar-restored" => {
                        find(Quick, "query").is_ok()
                            && find(Quick, "month1").is_ok()
                            && find(Quick, "date41").is_ok()
                            && find(Quick, "week").is_ok()
                    }
                    "forecast-visible" => {
                        find(Quick, "week").is_ok()
                            && find(Quick, "source").is_ok()
                            && find(Quick, "date41").is_err()
                    }
                    "cities-visible" => {
                        find(Quick, "city0").is_ok() && find(Quick, "city7").is_ok()
                    }
                    "timer-silent" | "timer-chimed" | "timer-chimed-twice" => {
                        let expected = match k {
                            "timer-silent" => 0,
                            "timer-chimed" => 1,
                            _ => 2,
                        };
                        self.actions
                            .events
                            .iter()
                            .filter(|s| *s == "timer-chime")
                            .count()
                            == expected
                    }
                    "timer-running" => {
                        matches!(self.ui.timer.phase, model::countdown::Phase::Running(_))
                    }
                    "reminder-saved" => {
                        let stored = Store::load(&self.paths.profile, &self.paths.resources)?;
                        let rows = &stored.calendar_reminders;
                        rows.len() == 1
                            && rows[0].title == "项目复盘"
                            && rows[0].view()["time"] == "14:30"
                            && self.timers.contains_key(&Timer::Reminders)
                    }
                    "reminder-two" => self.store.calendar_reminders.len() == 2,
                    "reminder-fired" => {
                        self.actions
                            .events
                            .iter()
                            .filter(|s| *s == "reminder-chime")
                            .count()
                            == 1
                            && self.ui.reminder_alert.len() == 1
                            && self.ui.reminder_alert[0]["title"] == "项目复盘"
                            && Store::load(&self.paths.profile, &self.paths.resources)?
                                .calendar_reminders
                                .is_empty()
                            && !self.timers.contains_key(&Timer::Reminders)
                            && self.shell.windows[&Finder].ui.island_target("calendar")
                    }
                    "timer-extended" => {
                        self.ui.timer.seconds == 120
                            && matches!(self.ui.timer.phase, model::countdown::Phase::Running(_))
                            && self.timers.contains_key(&Timer::Countdown)
                    }
                    "timer-paused-extended" => {
                        self.ui.timer.seconds == 180
                            && matches!(self.ui.timer.phase, model::countdown::Phase::Paused(_))
                            && !self.timers.contains_key(&Timer::Countdown)
                    }
                    "timer-paused" => {
                        matches!(self.ui.timer.phase, model::countdown::Phase::Paused(_))
                            && self.ui.deadline == 0
                    }
                    "timer-ended" => {
                        self.ui.timer.phase == model::countdown::Phase::Finished
                            && self.ui.deadline == 0
                            && self.shell.windows[&Finder].ui.island_target("timer")
                    }
                    "fits" => w.is_some_and(|q| q.ui.content_fits()),
                    "day" => w.is_some_and(|q| q.ui.has_day()),
                    "settled" => {
                        self.shell.windows[&DockRole]
                            .ui
                            .wait()
                            .is_none_or(|v| v > Duration::from_millis(300))
                            && !self.shell.windows.contains_key(&Quick)
                    }
                    "closed" => self.ui.panel.is_none() && !self.shell.windows.contains_key(&Quick),
                    "folder-added" => !self.store.folder_paths.is_empty(),
                    "shelf-added" => !self.store.shelf_paths.is_empty(),
                    "input" | "mixer" => self.ui.panel.as_ref().is_some_and(|p| {
                        p.sound
                            == if k == "input" {
                                Sound::Input
                            } else {
                                Sound::Mixer
                            }
                    }),
                    "inset-draft" => self.store.prefs["dockInset"] == 8 && self.ui.dock.inset == 8.,
                    "inset-applied" => {
                        self.store.prefs["dockInset"] == 16 && self.ui.dock.inset == 16.
                    }
                    "original-spacing" => {
                        self.store.prefs["balanceIcons"] == false
                            && self.store.text("position") == "bottom"
                    }
                    "conditional" => {
                        self.store.prefs["hide"] == false
                            && self.store.prefs["hideMaximized"] == true
                            && self.store.prefs["balanceIcons"] == true
                    }
                    "dock-hidden" => self.ui.hidden,
                    "dock-shown" => {
                        !self.ui.hidden && !self.shell.windows[&DockRole].ui.hits.is_empty()
                    }
                    "dock-settled" => {
                        self.ui.hidden && self.shell.windows[&DockRole].ui.hits.is_empty()
                    }
                    "bar-auto" | "bar-always" => {
                        self.store.on("alwaysShowTopBar") == (k == "bar-always")
                    }
                    "hidden" | "visible" => self.shell.windows[&Finder].visible == (k == "visible"),
                    _ => {
                        self.ui.mode().is_some_and(|m| m.key() == k)
                            && w.is_some_and(|q| {
                                q.visible && q.ui.frames > 0 && q.ui.hits.len() > 1
                            })
                    }
                };
                if !valid {
                    return Err(format!("failed {k}, current {:?}", self.ui.mode()).into());
                }
                if k == "calendar" {
                    if let Some(t) = c.click.take() {
                        c.times.push(t.elapsed().as_secs_f64() * 1000.);
                    }
                }
            }
            Step::End => {
                if let Some(e) = &mut c.edge {
                    e.begin("end", [true, true]);
                    fs::write(
                        c.dir.join("edges.json"),
                        serde_json::to_vec_pretty(&e.records)?,
                    )?;
                    if e.failed {
                        return Err("edge regression: inspect edges.json".into());
                    }
                }
                let result = json!({"passed":c.results.len(),"totalMs":c.started.elapsed().as_millis(),"observed":{"dragTrace":{"frames":c.frames,"paintMs":c.paint,"targets":c.changed},"maxDragOverMs":c.max_ole},"timings":c.times,"events":self.actions.events});
                fs::write(c.dir.join("steps.json"), serde_json::to_vec(&c.results)?)?;
                fs::write(
                    c.dir.join("timing.json"),
                    serde_json::to_vec_pretty(&result)?,
                )?;
                self.closing = true;
            }
        }
        c.results
            .push(json!({"step":format!("{step:?}"),"ms":start.elapsed().as_secs_f64()*1000.}));
        Ok(())
    }
}
