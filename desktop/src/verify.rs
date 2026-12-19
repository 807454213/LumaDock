//! Native regression and pacing driver. Never part of a distribution build.
use crate::{model::views::Role, Paths};
use serde_json::Value;
use std::{collections::VecDeque, path::PathBuf, time::Instant};
use windows::Win32::System::{Com::IDataObject, Ole::IDropTarget};
#[derive(Debug)]
pub enum Step {
    Wait(u64),
    Phase(&'static str),
    Shot(Role, &'static str),
    Click(Role, &'static str),
    Page(&'static str),
    Close,
    Check(&'static str),
    Drag(&'static str, i32),
    Leave(bool),
    Move(usize),
    Sweep(u32),
    Start,
    Stop,
    Settings,
    Hidden(bool),
    Music,
    Aim(&'static str),
    ResetGraphics,
    Activity(bool),
    End,
}
pub struct Check {
    pub dir: PathBuf,
    pub started: Instant,
    pub next: Instant,
    pub queue: VecDeque<Step>,
    pub results: Vec<Value>,
    pub times: Vec<f64>,
    pub click: Option<Instant>,
    pub drag: Option<(IDropTarget, IDataObject)>,
    pub measuring: Option<Instant>,
    pub frames: Vec<f64>,
    pub paint: Vec<f64>,
    pub last_frame: u64,
    pub trace_role: Role,
    pub compositor: Vec<(i64, f64)>,
    pub max_ole: f64,
    pub changed: usize,
}
impl Check {
    pub fn new(paths: &Paths) -> Self {
        use Role::{Dock, Finder as F, Quick as Q, Settings as S};
        use Step::*;
        let mut q = VecDeque::new();
        let drag = crate::switch("--drag-benchmark");
        let stress = crate::switch("--stress-panels");
        let dock = crate::switch("--dock-benchmark");
        if dock {
            q.extend([Wait(2900), Phase("drag"), Start]);
            for i in 0..360 {
                q.extend([Sweep(i), Wait(8)])
            }
            q.extend([Stop, Phase("settled"), Wait(950)]);
        } else if drag {
            q.extend([Wait(2900), Phase("drag"), Start]);
            for (id, count) in [
                ("folders", 44),
                ("shelf", 55),
                ("folders", 40),
                ("shelf", 18),
                ("folders", 16),
            ] {
                for i in 0..count {
                    q.extend([Drag(id, i % 11 - 5), Wait(10)]);
                }
                if count == 44 {
                    q.push_back(Check("preview"))
                }
                if count == 55 {
                    q.push_back(Check("shelf"))
                }
            }
            q.extend([Leave(false), Wait(450), Stop, Phase("settled"), Wait(950)]);
        } else if stress {
            q.extend([Wait(2500), Phase("idle"), Wait(3500)]);
            let count = if crate::switch("--long-idle") { 4 } else { 2 };
            for (a, b) in [
                ("switch1", "after12"),
                ("switch2", "after24"),
                ("switch3", "after36"),
                ("switch4", "after48"),
            ]
            .into_iter()
            .take(count)
            {
                q.push_back(Phase(a));
                for _ in 0..3 {
                    for id in ["calendar", "folders", "shelf", "volume"] {
                        q.extend([Page(id), Wait(280), Check(id), Close, Wait(120)]);
                    }
                }
                q.extend([Phase(b), Wait(4000)]);
            }
            if count == 4 {
                q.extend([Wait(120000), Phase("idle120"), Wait(4000)])
            }
        } else {
            if paths.bench {
                q.extend([Phase("boot"), Wait(14000), Phase("idle"), Wait(10000)]);
            } else {
                q.extend([
                    Wait(1500),
                    Check("boot"),
                    Shot(F, "finder"),
                    Shot(Dock, "dock"),
                    Move(2),
                    Wait(360),
                    Shot(Dock, "hover"),
                ]);
            }
            q.push_back(Phase("click"));
            for i in 0..6 {
                q.extend([Click(F, "island-time"), Check("calendar")]);
                if i < 5 {
                    q.extend([Wait(125), Close, Wait(430)]);
                }
            }
            if paths.bench {
                q.extend([
                    Wait(1800),
                    Phase("calendar"),
                    Wait(7000),
                    Close,
                    Phase("cooldown"),
                    Wait(30000),
                    Phase("closed30"),
                    Wait(8000),
                ]);
            } else {
                q.extend([
                    Shot(Q, "calendar"),
                    Click(Q, "month2"),
                    Click(Q, "date12"),
                    Wait(100),
                    Check("day"),
                    Close,
                    Drag("folders", 0),
                    Wait(330),
                    Check("preview"),
                    Shot(F, "drag"),
                    Shot(Q, "folder-preview"),
                    Leave(true),
                    Wait(470),
                    Check("folder-added"),
                    Close,
                    Drag("shelf", 0),
                    Wait(445),
                    Check("shelf"),
                    Leave(true),
                    Wait(350),
                    Check("shelf-added"),
                    Shot(Q, "shelf"),
                    Close,
                    Click(F, "folders"),
                    Wait(100),
                    Check("folders"),
                    Check("fits"),
                    Shot(Q, "folders"),
                    Close,
                    Click(F, "controls"),
                    Wait(260),
                    Check("controls"),
                    Shot(Q, "controls"),
                    Click(Q, "battery"),
                    Wait(100),
                    Check("battery"),
                    Click(Q, "back"),
                    Wait(90),
                    Check("controls"),
                    Click(Q, "wifi"),
                    Wait(160),
                    Check("wifi"),
                    Click(Q, "back"),
                    Wait(90),
                    Check("controls"),
                    Click(Q, "bluetooth"),
                    Wait(160),
                    Check("bluetooth"),
                    Click(Q, "back"),
                    Wait(90),
                    Check("controls"),
                    Click(Q, "volume"),
                    Wait(900),
                    Check("volume"),
                    Shot(Q, "volume"),
                    Click(Q, "input"),
                    Wait(440),
                    Check("input"),
                    Shot(Q, "input"),
                    Click(Q, "output"),
                    Click(Q, "mixer"),
                    Wait(100),
                    Check("mixer"),
                    Shot(Q, "mixer"),
                    Close,
                ]);
                for key in [
                    "brightness",
                    "battery",
                    "wifi",
                    "bluetooth",
                    "power",
                    "trash",
                ] {
                    q.extend([Page(key), Wait(340), Check(key), Shot(Q, key)]);
                    if key == "power" {
                        q.push_back(Check("fits"))
                    }
                    q.push_back(Close);
                }
                q.extend([
                    Drag("folders", 0),
                    Wait(360),
                    Check("preview"),
                    Shot(Q, "folder-targets"),
                    Leave(false),
                    Wait(350),
                    Check("closed"),
                ]);
                // Switch the actual native popup, including same-mode close and stale-frame boundaries.
                for id in [
                    "volume",
                    "calendar",
                    "folders",
                    "controls",
                    "power",
                    "shelf",
                    "brightness",
                    "calendar",
                    "controls",
                    "folders",
                    "calendar",
                    "battery",
                ] {
                    q.extend([Page(id), Wait(80), Check(id), Close, Check("closed")]);
                }
                q.extend([
                    Music,
                    Wait(160),
                    Shot(F, "music"),
                    Aim("island-song"),
                    Wait(325),
                    Check("music-controls"),
                    Shot(F, "music-hover"),
                    Click(F, "island-song"),
                    Wait(100),
                    Check("media"),
                    Shot(Q, "song"),
                    Close,
                    Aim(""),
                    Activity(true),
                    Wait(300),
                    Check("small-island"),
                    Shot(F, "dual"),
                    Activity(false),
                    Settings,
                    Wait(160),
                    Shot(S, "settings"),
                    ResetGraphics,
                    Wait(100),
                    Check("renderer"),
                    Shot(S, "reset"),
                    Click(S, "lowMemoryRendering"),
                    Wait(230),
                    Check("renderer"),
                    Shot(S, "switched"),
                    Click(S, "lowMemoryRendering"),
                    Wait(230),
                    Check("renderer"),
                ]);
                for id in ["bar", "dock", "island", "icons", "update"] {
                    q.extend([
                        Click(S, id),
                        Wait(120),
                        Shot(
                            S,
                            match id {
                                "bar" => "bar-settings",
                                "dock" => "dock-settings",
                                "icons" => "icon-settings",
                                "island" => "island-settings",
                                _ => "update-settings",
                            },
                        ),
                    ]);
                }
                q.extend([
                    Click(S, "island"),
                    Wait(90),
                    Click(S, "islandTheme-glass"),
                    Wait(240),
                    Shot(F, "glass-music"),
                    Click(S, "close"),
                    Hidden(true),
                    Wait(100),
                    Check("hidden"),
                    Hidden(false),
                    Wait(120),
                    Check("visible"),
                ]);
            }
        }
        q.push_back(End);
        Self {
            dir: paths.profile.clone(),
            started: Instant::now(),
            next: Instant::now(),
            queue: q,
            results: vec![],
            times: vec![],
            click: None,
            drag: None,
            measuring: None,
            frames: vec![],
            paint: vec![],
            last_frame: 0,
            trace_role: if dock { Dock } else { F },
            compositor: vec![],
            max_ole: 0.,
            changed: 0,
        }
    }
}

thread_local! {static SLOW:std::cell::RefCell<Vec<Value>>=const{std::cell::RefCell::new(Vec::new())};}
pub fn timings() -> Vec<Value> {
    SLOW.take()
}
pub struct Stage(&'static str, Instant);
pub fn stage(name: &'static str) -> Stage {
    Stage(name, Instant::now())
}
impl Drop for Stage {
    fn drop(&mut self) {
        let ms = self.1.elapsed().as_secs_f64() * 1000.;
        if ms >= 4. {
            SLOW.with_borrow_mut(|t| {
                if t.len() < 128 {
                    t.push(serde_json::json!([self.0, ms]))
                }
            })
        }
    }
}
