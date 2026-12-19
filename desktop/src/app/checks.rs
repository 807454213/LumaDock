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
                if let Some(stats) = w.ui.canvas.target().frame_stats() {
                    c.compositor.push(stats)
                }
            }
            if c.trace_role == Finder {
                w.ui.trace_frame();
            }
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
            Step::Phase(k) => fs::write(c.dir.join("phase"), k)?,
            Step::Wait(ms) => c.next = delayed(ms),
            Step::Start => {
                crate::verify::timings();
                c.measuring = Some(Instant::now());
                c.last_frame = self.shell.windows[&c.trace_role].ui.frames;
            }
            Step::Stop => {
                c.measuring = None;
                if c.frames.len() < 35 || c.changed < 5 {
                    return Err("incomplete drag trace".into());
                }
            }
            Step::Shot(r, name) => {
                let w = self
                    .shell
                    .windows
                    .get_mut(&r)
                    .ok_or_else(|| format!("missing {name}"))?;
                w.ui.canvas.shot = Some(c.dir.join(format!("{name}.png")));
                w.ui.draw(
                    w.hwnd,
                    w.bounds,
                    self.desktop.screen.scale as f32,
                    &self.desktop.icons,
                )?;
            }
            Step::Click(r, k) => {
                let (x, y) = find(r, k)?;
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
            Step::Aim(id) => {
                let p = if id.is_empty() {
                    None
                } else {
                    Some(find(Finder, id)?)
                };
                let w = self.shell.windows.get_mut(&Finder).unwrap();
                w.ui.input(p.map_or(Input::Leave, |(x, y)| Input::Move(x, y)), w.hwnd);
            }
            Step::Activity(active) => {
                // UI fixture only. Never schedule an actual shutdown.
                self.ui.deadline = if active {
                    chrono::Local::now().timestamp_millis() as u64 + 28 * 60000
                } else {
                    0
                };
                self.mark(Finder);
            }
            Step::ResetGraphics => {
                self.release_graphics();
                crate::ui::Runtime::reset(self.store.on("lowMemoryRendering"))?;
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
                    "boot" => {
                        [Finder, DockRole].iter().all(|k| {
                            self.shell.windows.get(k).is_some_and(|w| {
                                w.visible && w.ui.frames > 0 && !w.ui.hits.is_empty()
                            })
                        }) && self.shell.windows.len() == 2
                    }
                    "preview" => self
                        .ui
                        .panel
                        .as_ref()
                        .is_some_and(|p| p.preview && p.mode == Mode::Folders),
                    "renderer" => self.shell.windows.values().filter(|w| w.visible).all(|w| {
                        w.ui.canvas.target().backend()
                            == if self.store.on("lowMemoryRendering") {
                                "warp"
                            } else {
                                "hardware"
                            }
                    }),
                    "music-controls" => [
                        "island-previous",
                        "island-pause",
                        "island-next",
                        "island-time",
                    ]
                    .iter()
                    .all(|id| {
                        self.shell.windows[&Finder]
                            .ui
                            .hits
                            .iter()
                            .any(|h| h.id == *id)
                    }),
                    "small-island" => self.shell.windows[&Finder]
                        .ui
                        .hits
                        .iter()
                        .any(|h| h.id == "island-extra"),
                    "fits" => w.is_some_and(|q| q.ui.content_fits()),
                    "day" => w.is_some_and(|q| q.ui.has_day()),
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
                let result = json!({"passed":c.results.len(),"totalMs":c.started.elapsed().as_millis(),"observed":{"surface":format!("{:?}",c.trace_role),"compositor":c.compositor,"slowStages":crate::verify::timings(),"graphics":self.shell.windows[&DockRole].ui.canvas.target().backend(),"dragTrace":{"frames":c.frames,"paintMs":c.paint,"targets":c.changed},"maxDragOverMs":c.max_ole},"timings":c.times,"events":self.actions.events});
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
