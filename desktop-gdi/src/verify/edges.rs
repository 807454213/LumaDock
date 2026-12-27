//! Verification only. Record transitions after flush, including ones that
//! would be missed by a single assertion at the end of an animation.
use super::{Step, VecDeque};
use serde_json::{json, Value};
use std::time::Instant;

#[derive(Default)]
pub struct Trace {
    phase: Option<(&'static str, Instant, [bool; 2])>,
    last: [bool; 2],
    changes: [u32; 2],
    ms: [Option<u128>; 2],
    pub records: Vec<Value>,
    pub failed: bool,
}
impl Trace {
    pub fn observe(&mut self, visible: [bool; 2]) {
        if let Some((_, begin, _)) = self.phase {
            for (i, &v) in visible.iter().enumerate() {
                if v != self.last[i] {
                    self.changes[i] += 1;
                    self.ms[i].get_or_insert_with(|| begin.elapsed().as_millis());
                }
            }
        }
        self.last = visible;
    }
    pub fn begin(&mut self, name: &'static str, expected: [bool; 2]) {
        if let Some((label, _, target)) = self.phase.take() {
            let ok = self.last == target && self.changes.iter().all(|&n| n <= 1);
            self.failed |= !ok;
            self.records.push(json!({"case":label,"visible":self.last,"expected":target,"transitions":self.changes,"ms":self.ms,"ok":ok}));
        }
        self.changes = [0; 2];
        self.ms = [None; 2];
        self.phase = Some((name, Instant::now(), expected));
    }
}

pub fn queue(q: &mut VecDeque<Step>) {
    use Step::*;
    let off = [false, false];
    let on = [true, true];
    q.extend([
        Wait(1100),
        Check("boot"),
        DockPointer("enable"),
        DockPointer("away"),
        Wait(1100),
        Edge("enter", off),
        FrameWindow(true),
        Wait(350),
        Phase("idle"),
        Wait(16000),
        Phase("exercise"),
    ]);
    for _ in 0..4 {
        q.extend([
            Edge("brush", off),
            TopEdge,
            Wait(32),
            DockPointer("quick-edge"),
            Wait(32),
            DockPointer("away"),
            Wait(1020),
            Edge("bounce", off),
        ]);
        for _ in 0..3 {
            q.extend([
                TopEdge,
                Wait(24),
                DockPointer("away"),
                DockPointer("edge"),
                Wait(24),
                DockPointer("away"),
                Wait(32),
            ]);
        }
        q.extend([
            Wait(1040),
            Edge("top", [true, false]),
            TopEdge,
            Wait(350),
            Edge("bar-panel", [true, false]),
            Page("calendar"),
            DockPointer("away"),
            Wait(820),
            Check("calendar"),
            Close,
            Edge("leave-bar", off),
            Wait(390),
            Edge("dock", [false, true]),
            DockPointer("edge"),
            Wait(360),
            Edge("dock-panel", [false, true]),
            DockCalendar,
            DockPointer("away"),
            Wait(870),
            Check("calendar"),
            Close,
            Edge("leave-dock", off),
            Wait(1030),
        ]);
    }
    q.extend([
        Edge("monitor-refresh", off),
        MonitorRefresh,
        Wait(180),
        Edge("physical-edge", [false, true]),
        DockRim,
        Wait(950),
        Edge("panel-focus", [false, true]),
        DockCalendar,
        DockPointer("away"),
        MissingFrame,
        Wait(780),
        Check("calendar"),
        Close,
        Edge("slide-brush", off),
        DockPointer("away"),
        Wait(695),
        DockPointer("quick-edge"),
        Wait(420),
        Edge("restore", on),
        FrameWindow(false),
        NoAutoHide,
        Wait(340),
    ]);
    for _ in 0..3 {
        q.extend([
            Edge("fullscreen", off),
            FrameWindow(true),
            Wait(30),
            FrameWindow(false),
            Wait(32),
            FrameWindow(true),
            Wait(500),
            Edge("focus-gap", off),
            MissingFrame,
            Wait(40),
            FrameWindow(true),
            Wait(350),
            Edge("exit", on),
            FrameWindow(false),
            Wait(35),
            FrameWindow(true),
            Wait(30),
            FrameWindow(false),
            Wait(510),
        ]);
    }
    q.extend([Edge("adjacent", on), BarFrame(true, false, true), Wait(200)]);
}
