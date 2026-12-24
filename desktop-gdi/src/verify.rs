//! Native regression and pacing driver. Never part of a distribution build.
use crate::{model::views::Role, Paths};
use serde_json::Value;
use std::{collections::VecDeque, path::PathBuf, time::Instant};
use windows::Win32::System::{Com::IDataObject, Ole::IDropTarget};
#[derive(Debug)]
pub enum Step {
    Wait(u64),
    Phase(&'static str),
    Capture(Role, u32),
    Shot(Role, &'static str),
    Hover(Role, &'static str),
    Click(Role, &'static str),
    BarClick(&'static str),
    Page(&'static str),
    Close,
    Check(&'static str),
    Drag(&'static str, i32),
    Leave(bool),
    Move(usize),
    DockPointer(&'static str),
    Sweep(u32),
    Start,
    Stop,
    Settings,
    Hidden(bool),
    BarFrame(&'static str, bool, bool),
    Weather,
    WeatherOffline,
    Query,
    Scroll(i32),
    Island(&'static str),
    Music,
    PercentTrack,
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
        if crate::switch("--studio-check") {
            q.extend([
                Wait(1400),
                Check("boot"),
                Settings,
                Wait(320),
                Click(S, "theme-dawn"),
                Wait(360),
                Shot(S, "dawn"),
                Click(S, "close"),
                Wait(250),
                Weather,
                Music,
                Wait(350),
                Shot(F, "finder"),
                Hover(F, "island-time"),
                Wait(430),
                Shot(F, "transport"),
                Shot(Dock, "dock"),
                Page("controls"),
                Wait(480),
                Check("fits"),
                Shot(Q, "center"),
                Click(Q, "now-playing"),
                Wait(440),
                Check("media"),
                Shot(Q, "song"),
                Click(Q, "back"),
                Wait(410),
                Check("controls"),
                Close,
                Wait(260),
                Page("calendar"),
                Wait(580),
                Shot(Q, "calendar"),
                Close,
                Wait(260),
                Click(F, "appearance"),
                Wait(380),
                Settings,
                Wait(330),
                Shot(S, "night"),
                Click(S, "bar"),
                Wait(290),
                Shot(S, "bar-options"),
                Click(S, "dock"),
                Wait(260),
                Shot(S, "dock-options"),
                Click(S, "island"),
                Wait(270),
                Shot(S, "island-options"),
                Click(S, "close"),
                Wait(240),
                Page("controls"),
                Wait(450),
                Shot(Q, "night-center"),
                Close,
                Wait(260),
                Page("calendar"),
                Wait(450),
                Shot(Q, "night-calendar"),
                Close,
                Wait(250),
                Page("volume"),
                Wait(650),
                Shot(Q, "night-audio"),
                Click(Q, "input"),
                Wait(550),
                Shot(Q, "night-mic"),
                Close,
                Wait(230),
                Click(F, "appearance"),
                Wait(290),
                Check("closed"),
                Check("dawn"),
            ]);
        } else if crate::switch("--bar-visibility-check") {
            q.extend([
                Wait(1200),
                Check("boot"),
                Settings,
                Wait(320),
                Click(S, "bar"),
                Wait(320),
                Shot(S, "default"),
                Check("bar-auto"),
                BarFrame("vlc.exe", false, false),
                Wait(100),
                Check("visible"),
                BarFrame("cs2.exe", true, true),
                Wait(100),
                Check("visible"),
                BarFrame("cs2.exe", true, false),
                Wait(100),
                Check("hidden"),
                BarFrame("chrome.exe", true, false),
                Wait(120),
                Check("visible"),
                BarFrame("powerpnt.exe", true, false),
                Wait(100),
                Check("visible"),
                BarFrame("vlc.exe", true, false),
                Wait(110),
                Check("hidden"),
                Click(S, "alwaysShowTopBar"),
                Wait(300),
                Check("bar-always"),
                Check("visible"),
                Shot(S, "always"),
                BarFrame("cs2.exe", true, false),
                Wait(120),
                Check("visible"),
                Click(S, "alwaysShowTopBar"),
                Wait(300),
                Check("bar-auto"),
                Check("hidden"),
                BarFrame("msedge.exe", true, false),
                Wait(130),
                Check("visible"),
                BarFrame("", false, false),
                Click(S, "close"),
                Wait(150),
            ]);
        } else if crate::switch("--bar-toggle-check") {
            q.extend([Wait(1100), Check("boot"), Weather]);
            for (id, mode) in [
                ("island-time", "calendar"),
                ("folders", "folders"),
                ("shelf", "shelf"),
                ("controls", "controls"),
                ("volume", "volume"),
                ("menu", "power"),
                ("wifi", "wifi"),
                ("bluetooth", "bluetooth"),
                ("brightness", "brightness"),
                ("battery", "battery"),
            ] {
                q.extend([
                    BarClick(id),
                    Wait(190),
                    Check(mode),
                    BarClick(id),
                    Wait(110),
                    Check("closed"),
                ]);
            }
            q.extend([
                BarClick("settings"),
                Wait(300),
                Check("settings-open"),
                BarClick("settings"),
                Wait(160),
                Check("settings-closed"),
                BarClick("island-time"),
                Wait(180),
                Click(Q, "week"),
                Wait(190),
                Check("weather-detail"),
                BarClick("island-time"),
                Wait(100),
                Check("closed"),
                BarClick("folders"),
                Wait(150),
                BarClick("controls"),
                Wait(180),
                Check("controls"),
                Click(Q, "battery"),
                Wait(190),
                Check("battery"),
                BarClick("controls"),
                Wait(100),
                Check("closed"),
                BarClick("controls"),
                Wait(180),
                Click(Q, "battery"),
                Wait(190),
                BarClick("battery"),
                Wait(180),
                Check("direct-battery"),
                BarClick("battery"),
                Wait(100),
                Check("closed"),
                BarClick("folders"),
                Wait(140),
                BarClick("blank"),
                Wait(100),
                Check("closed"),
                BarClick("controls"),
                Wait(100),
                BarClick("controls"),
                Wait(60),
                BarClick("controls"),
                Wait(160),
                Check("controls"),
                Close,
                Check("closed"),
            ]);
        } else if crate::switch("--dock-hide-check") {
            q.extend([
                Wait(1000),
                Check("boot"),
                DockPointer("enable"),
                Wait(720),
                DockPointer("away"),
                Wait(320),
                Check("dock-hidden"),
            ]);
            for blank in ["above", "margin"] {
                q.extend([
                    DockPointer("edge"),
                    Wait(320),
                    Check("dock-shown"),
                    DockPointer("icon"),
                    Wait(720),
                    DockPointer("icon"),
                    Check("dock-shown"),
                    Shot(Dock, "on-icon"),
                    DockPointer(blank),
                    Wait(720),
                    DockPointer("away"),
                    Check("dock-hidden"),
                    // Expanding the window region to animate the exit can
                    // deliver a move over empty space without any user input.
                    DockPointer(blank),
                    Check("dock-hidden"),
                    Wait(340),
                    DockPointer("away"),
                    Check("dock-settled"),
                    Shot(Dock, blank),
                ]);
            }
            // A real visit to the thin edge between pointer polls must still wake it.
            q.extend([DockPointer("quick-edge"), Wait(320), Check("dock-shown")]);
        } else if crate::switch("--fixes-check") {
            q.extend([
                Wait(1500),
                Check("boot"),
                Settings,
                Wait(350),
                Click(S, "first-display"),
                Wait(250),
                Click(S, "first-display"),
                Wait(300),
                Check("same-display"),
                Shot(S, "display"),
                Click(S, "theme-pearl"),
                Wait(220),
                Click(S, "theme-pearl"),
                Wait(280),
                Check("same-theme"),
                Click(S, "close"),
                Wait(240),
                Weather,
                WeatherOffline,
                Page("calendar"),
                Wait(400),
                Check("weather-failed"),
                Shot(Q, "retry"),
                Click(Q, "week"),
                Wait(240),
                Shot(Q, "week-error"),
                Weather,
                Click(Q, "weather-retry"),
                Wait(260),
                Check("weather-recovered"),
                Click(Q, "week"),
                Wait(340),
                Check("forecast-visible"),
                Shot(Q, "forecast"),
                Close,
                Wait(300),
                Island("block-watch"),
                Wait(650),
                Island("unblock-watch"),
                Wait(5600),
                Island("file"),
                Wait(1900),
                Island("download"),
                Island("finish"),
                Wait(1700),
                Island("finished"),
            ]);
        } else if crate::switch("--holiday-check") {
            use chrono::{Datelike, Local};
            q.extend([
                Wait(1250),
                Check("boot"),
                Weather,
                Page("calendar"),
                Wait(420),
                Check("calendar"),
                Shot(Q, "today"),
            ]);
            let now = Local::now();
            let mut month = now.year() * 12 + now.month() as i32;
            // Use the actual month arrows and date tiles, including a dual festival.
            for (year, number, tile, name) in [
                (2026, 12, "date25", "christmas"),
                (2026, 12, "date12", "ordinary"),
                (2027, 1, "date34", "makeup"),
                (2027, 2, "date5", "spring"),
                (2027, 2, "date7", "break"),
                (2027, 2, "date13", "valentine"),
                (2027, 2, "date19", "lantern"),
                (2020, 10, "date3", "both-rest"),
                (2031, 10, "date2", "both"),
            ] {
                let next = year * 12 + number;
                for _ in 0..month.abs_diff(next) {
                    q.push_back(Click(Q, if next > month { "month2" } else { "month0" }));
                }
                month = next;
                q.extend([
                    Click(Q, tile),
                    Wait(270),
                    Check("day"),
                    Check("fits"),
                    Shot(Q, name),
                ]);
            }
            q.extend([
                Click(Q, "month1"),
                Wait(300),
                Shot(Q, "back"),
                Click(Q, "week"),
                Wait(420),
                Check("forecast-visible"),
                Shot(Q, "week"),
                Close,
                Check("closed"),
            ]);
        } else if crate::switch("--weather-check") {
            q.extend([
                Wait(1300),
                Check("boot"),
                Weather,
                Page("calendar"),
                Wait(430),
                Check("calendar"),
                Shot(Q, "day"),
                Click(Q, "week"),
                Wait(420),
                Check("forecast-visible"),
                Check("weather-detail"),
                Shot(Q, "opened"),
                Click(Q, "hourly"),
                Wait(260),
                Check("hourly-visible"),
                Shot(Q, "hourly"),
                Click(Q, "period-0"),
                Wait(190),
                Check("hourly-midnight"),
                Click(Q, "hour-row-3"),
                Wait(190),
                Shot(Q, "dawn"),
                Click(Q, "chart-23"),
                Wait(190),
                Check("hourly-night"),
                Shot(Q, "last"),
                Scroll(120),
                Wait(180),
                Check("hourly-afternoon"),
                Click(Q, "week"),
                Wait(210),
                Check("weather-detail"),
                Click(Q, "forecast-1"),
                Wait(210),
                Check("hourly-afternoon"),
                Shot(Q, "tomorrow"),
                Click(Q, "week"),
                Wait(210),
                Check("weather-detail"),
                Scroll(-1200),
                Wait(280),
                Shot(Q, "week"),
                Scroll(1200),
                Wait(260),
                Shot(Q, "top"),
                Click(Q, "week"),
                Wait(310),
                Check("fits"),
                Check("calendar-restored"),
                Shot(Q, "collapsed"),
                Click(Q, "query"),
                Query,
                Click(Q, "search"),
                Wait(390),
                Check("cities-visible"),
                Shot(Q, "cities"),
                Click(Q, "city7"),
                Wait(300),
                Check("fits"),
                Shot(Q, "selected"),
                Click(Q, "week"),
                Wait(300),
                Check("weather-detail"),
                Click(Q, "close"),
                Wait(220),
                Check("closed"),
            ]);
        } else if crate::switch("--island-check") {
            q.extend([
                Wait(2700),
                Check("boot"),
                Music,
                Wait(520),
                Shot(F, "playing"),
                Hover(F, "island-time"),
                Wait(370),
                Shot(F, "hover"),
                Island("press"),
                Wait(190),
                Check("closed"),
                Wait(560),
                Check("expanded"),
                Island("up"),
                Wait(340),
                Check("media"),
                Check("fits"),
                Shot(Q, "expanded"),
                Close,
                Wait(220),
                Click(F, "island-song"),
                Wait(450),
                Check("compact"),
                Close,
                Wait(200),
                Island("timer"),
                Wait(250),
                Island("forward"),
                Wait(500),
                Island("power"),
                Shot(F, "timer"),
                Click(F, "island-activity"),
                Wait(380),
                Check("power"),
                Close,
                Wait(140),
                Island("back"),
                Wait(350),
                Island("music"),
                Island("buds"),
                Wait(480),
                Island("bluetooth"),
                Shot(F, "earbuds"),
                Island("unplug"),
                Wait(400),
                Island("battery"),
                Shot(F, "battery"),
                Island("plug"),
                Wait(510),
                Island("battery"),
                Shot(F, "charging"),
                Island("file"),
                Wait(1700),
                Island("download"),
                Shot(F, "download"),
                Island("finish"),
                Wait(1600),
                Island("finished"),
                Island("drop"),
                Wait(520),
                Check("shelf-added"),
                Island("shelf"),
                Shot(F, "shelf"),
                Click(F, "island-activity"),
                Wait(380),
                Check("shelf"),
                Close,
                Wait(220),
                Click(F, "island-time"),
                Wait(400),
                Check("calendar"),
                Close,
                Check("closed"),
                Wait(3500),
                Island("music"),
            ]);
        } else if crate::switch("--island-benchmark") {
            q.extend([
                Wait(2300),
                Check("boot"),
                Music,
                Wait(500),
                Phase("island"),
                Start,
            ]);
            for _ in 0..18 {
                q.extend([
                    Hover(F, "island-time"),
                    Wait(152),
                    Hover(F, "controls"),
                    Wait(152),
                ]);
            }
            q.extend([Stop, Wait(500)]);
        } else if crate::switch("--bluetooth-check") {
            // Opt in on a Windows machine with at least one paired device.
            // Only the test profile's presentation override is written.
            q.extend([
                Wait(1700),
                Check("boot"),
                Phase("idle"),
                Wait(2800),
                Page("bluetooth"),
                Wait(2600),
                Check("bluetooth"),
                Phase("list"),
                Shot(Q, "devices"),
                Hover(Q, "bt-device0"),
                Wait(100),
                Click(Q, "bt-device0"),
                Wait(170),
                Shot(Q, "picker"),
                Click(Q, "bt-watch"),
                Wait(290),
                Check("bt-manual"),
                Shot(Q, "changed"),
                Close,
                Check("closed"),
                Wait(400),
                Page("bluetooth"),
                Wait(2400),
                Check("bt-manual"),
                Click(Q, "bt-device0"),
                Wait(170),
                Shot(Q, "manual"),
                Click(Q, "back"),
                Wait(165),
                Check("bt-manual"),
                Click(Q, "bt-device0"),
                Wait(165),
                Click(Q, "bt-auto"),
                Wait(300),
                Check("bt-restored"),
                Shot(Q, "restored"),
                Phase("watching"),
                Wait(13000),
                Check("bt-restored"),
                Shot(Q, "refreshed"),
                Close,
                Check("closed"),
                Phase("closed"),
                Wait(14000),
                Check("closed"),
            ]);
        } else if crate::switch("--motion-check") {
            // Drive real hit regions in a private profile. Calendar is a
            // built-in item, so this never launches a user's pinned app.
            q.extend([
                Wait(1400),
                Check("boot"),
                Phase("idle"),
                Wait(1500),
                Phase("motion"),
                Hover(Dock, "calendar"),
                Wait(320),
                Shot(Dock, "rest"),
                Click(Dock, "calendar"),
                Wait(16),
                Shot(Dock, "press"),
                Wait(65),
                Shot(Dock, "lift"),
                Wait(78),
                Shot(Dock, "crest"),
                Wait(169),
                Shot(Dock, "return"),
                Wait(190),
                Shot(Dock, "landed"),
                Close,
                Wait(150),
                Hover(F, "controls"),
                Wait(45),
                Shot(F, "hover"),
                Wait(160),
                Click(F, "controls"),
                Wait(14),
                Check("controls"),
                Shot(F, "tap"),
                Shot(Q, "intro"),
                Wait(63),
                Shot(F, "spring"),
                Shot(Q, "appearing"),
                Wait(175),
                Shot(Q, "open"),
                Click(Q, "volume"),
                Wait(185),
                Click(Q, "input"),
                Wait(45),
                Check("input"),
                Shot(Q, "input-enter"),
                Wait(205),
                Shot(Q, "input-open"),
                Close,
                Drag("folders", 1),
                Wait(20),
                Shot(F, "drag1"),
                Wait(115),
                Shot(F, "drag2"),
                Wait(180),
                Shot(F, "drag3"),
                Drag("shelf", 1),
                Wait(120),
                Shot(F, "drag4"),
                Leave(false),
                Close,
                Wait(280),
                Hover(F, "island-time"),
                Wait(50),
                Shot(F, "clock1"),
                Wait(260),
                Shot(F, "clock2"),
                Music,
                Wait(45),
                Shot(F, "music1"),
                Wait(250),
                Shot(F, "music2"),
                Click(F, "island-song"),
                Wait(210),
                Check("media"),
                Shot(Q, "media"),
                PercentTrack,
                Wait(100),
                Check("media"),
                Shot(Q, "media-percent"),
                Close,
                Wait(660),
                Check("settled"),
                Settings,
                Wait(205),
                Click(S, "bar"),
                Wait(38),
                Shot(S, "bar-enter"),
                Wait(215),
                Shot(S, "bar-open"),
                Click(S, "close"),
                Phase("after"),
                Wait(1200),
            ]);
            // Capture actual displayed frames for review, never during timings.
            if crate::switch("--capture-motion") {
                q.extend([Wait(160), Hover(Dock, "trash"), Wait(330)]);
                for i in 0..50 {
                    match i {
                        2 => q.push_back(Hover(Dock, "calendar")),
                        16 => q.push_back(Click(Dock, "calendar")),
                        39 => q.push_back(Close),
                        40 => q.push_back(Hover(Dock, "trash")),
                        _ => {}
                    }
                    q.extend([Wait(22), Capture(Dock, i)]);
                }
            }
        } else if crate::switch("--device-benchmark") {
            q.extend([
                Phase("boot"),
                Wait(6000),
                Check("boot"),
                Phase("idle"),
                Wait(7500),
            ]);
            for id in ["controls", "volume", "battery"] {
                q.extend([Phase(id), Page(id), Wait(1200), Check(id), Close, Wait(180)]);
            }
            q.extend([
                Phase("cooldown"),
                Wait(30000),
                Phase("closed30"),
                Wait(2800),
                Phase("cooldown"),
                Wait(13800),
                Phase("closed46"),
                Wait(4500),
            ]);
        } else if dock {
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
                    Wait(38),
                    Shot(Dock, "rise1"),
                    Wait(66),
                    Shot(Dock, "rise2"),
                    Wait(256),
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
                    Check("fits"),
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
                    Check("fits"),
                    Shot(Q, "controls"),
                    Click(Q, "battery"),
                    Wait(200),
                    Check("battery"),
                    Click(Q, "back"),
                    Wait(140),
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
                    Click(F, "island-song"),
                    Wait(100),
                    Check("media"),
                    Check("fits"),
                    Shot(Q, "song"),
                    Close,
                    Settings,
                    Wait(160),
                    Shot(S, "settings"),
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
            max_ole: 0.,
            changed: 0,
        }
    }
}
