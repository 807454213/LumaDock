use super::*;
use crate::model::{
    geometry::{Dock, Mode, Panel},
    Config,
};

#[test]
fn compact_buttons_leave_blank_space_inert() {
    let slot = R(21., 140., 330., 32.);
    let hit = Button::Danger.target(slot, "解散分组");
    assert_eq!(hit.cy(), slot.cy());
    assert!(hit.has(slot.cx(), slot.cy()));
    assert!(!hit.has(30., slot.cy()));
    assert!(!hit.has(330., slot.cy()));
    assert_eq!(Button::Accent.target(slot, "连接").2, 72.);
    assert_eq!(Button::Segment(true).target(slot, "平衡").2, slot.2);
}

#[test]
fn folder_drag_cancels_on_exit_and_skips_unpinned_apps() {
    let mut v = View::new(
        Source {
            role: Role::Dock,
            generation: 1,
        },
        None,
    );
    v.data = json!({"items":[
        {"pinned":true,"path":"a.exe"},
        {"pinned":false,"path":"b.exe"},
        {"pinned":true,"path":"group:g","members":[]}
    ]});
    for (i, path) in ["a.exe", "b.exe", "group:g"].iter().enumerate() {
        v.hit(
            R(i as f32 * 60., 0., 60., 60.),
            &format!("app:{i}"),
            "open",
            json!(path),
        );
    }
    let hwnd = std::ptr::null_mut();
    v.input(Input::Over(30, 30), hwnd);
    let (key, deadline) = v.dock_join.clone().unwrap();
    assert_eq!(key, "a.exe");
    v.input(Input::Over(33, 30), hwnd);
    assert_eq!(v.dock_join.as_ref().unwrap().1, deadline);
    v.input(Input::Over(57, 30), hwnd);
    assert!(v.dock_join.is_none());
    v.input(Input::Over(90, 30), hwnd);
    assert!(v.dock_join.is_none());
    v.input(Input::Over(150, 30), hwnd);
    let (key, deadline) = v.dock_join.as_ref().unwrap();
    assert_eq!(key, "group:g");
    assert!(*deadline <= Instant::now());
    v.input(Input::Out, hwnd);
    assert!(v.dock_join.is_none() && v.over.is_empty() && v.requests.is_empty());
}

#[test]
fn full_folder_scroll_reaches_every_member_and_dissolve() {
    let _runtime = Runtime::start().unwrap();
    let config = Config::default();
    let members: Vec<_> = (0..crate::model::PIN_LIMIT)
        .map(|i| {
            json!({
                "name":format!("工具 {i}"), "path":format!("{i}.exe")
            })
        })
        .collect();
    let data = json!({"quickMode":"group","group":{"name":"工具","members":members}});
    let area = Rect::new(0., 0., 1280., 720.);
    let dock = Dock::new(&config, area, 6);
    let rect = Panel::new(Mode::Group, 130., 1).anchor(
        area,
        Rect::new(0., 0., 1280., 39.),
        dock,
        &config,
        &data,
    );
    let mut v = View::new(
        Source {
            role: Role::Quick,
            generation: 1,
        },
        None,
    );
    (v.w, v.h) = (rect.width as f32, rect.height as f32);
    let mut seen = std::collections::HashSet::new();
    for _ in 0..2 {
        v.hits.clear();
        v.canvas.begin(v.w as i32, v.h as i32, 1.).unwrap();
        v.quick(&data, &HashMap::new());
        for h in &v.hits {
            if h.id.starts_with("member:") && h.r.1 >= 47. && h.r.1 + h.r.3 <= v.h {
                seen.insert(h.id.clone());
            }
        }
        assert!(v.limit > 0.);
        v.scroll = v.limit;
    }
    assert_eq!(seen.len(), crate::model::PIN_LIMIT);
    assert!(v
        .hits
        .iter()
        .any(|h| h.id == "dissolve" && h.r.1 + h.r.3 <= v.h));
}

// Exercise the real layout and painter without issuing a power, audio or file command.
#[test]
fn compact_panels_fit_their_native_bounds_and_route_actions() {
    let _runtime = Runtime::start().unwrap();
    let config = Config::default();
    let mut data = json!({
        "devices":{"wifi":true,"bluetooth":true,"volume":52,"brightness":48},
        "hardware":{
            "battery":{"profile":"balanced","plans":{"one":"平衡","two":"节能"},"schemeId":"one","threshold":20},
            "brightness":{"items":[{"id":"one","name":"Display","value":48,"writable":true}]},
            "volume":{"items":[{"name":"Speakers","active":true,"id":"speakers"}]}
        },
        "soundPage":"output",
        "group":{"name":"工具","members":[{"name":"Editor","path":"editor.exe"}]}
    });
    for (width, scale) in [(355., 1.), (1920., 1.25), (1920., 1.5), (1920., 2.)] {
        let area = Rect::new(0., 0., width, 1080.);
        let dock = Dock::new(&config, area, 6);
        for (page, key, cmd) in [
            ("controls", "bluetooth", "center-page"),
            ("controls", "timer", "center-page"),
            ("timer", "start", "countdown"),
            ("power", "schedule", "schedule"),
            ("power", "cancel", "power"),
            ("trash", "empty", "trash"),
            ("group", "dissolve", "group"),
            ("battery", "balanced", "hardware"),
            ("volume", "input", "sound-page"),
            ("brightness", "refresh", "hardware"),
        ] {
            data["quickMode"] = json!(page);
            data["deadline"] = if key == "cancel" {
                json!(chrono::Local::now().timestamp_millis() + 1800000)
            } else {
                json!(0)
            };
            let panel = Panel::new(Mode::parse(page).unwrap(), 130., 1);
            let rect = panel.anchor(area, Rect::new(0., 0., width, 39.), dock, &config, &data);
            let mut v = View::new(
                Source {
                    role: Role::Quick,
                    generation: 1,
                },
                None,
            );
            (v.w, v.h, v.scale) = (rect.width as f32, rect.height as f32, scale);
            v.canvas
                .begin(
                    (v.w * scale).round() as i32,
                    (v.h * scale).round() as i32,
                    scale,
                )
                .unwrap();
            v.quick(&data, &HashMap::new());
            let target = v
                .hits
                .iter()
                .find(|h| h.id == key)
                .unwrap_or_else(|| panic!("{page} missing {key}"));
            assert_eq!(target.cmd, cmd);
            assert_eq!(v.limit, 0., "{page} requires scrolling at {width}");
            for h in &v.hits {
                assert!(
                    h.r.0 >= 0.
                        && h.r.1 >= 0.
                        && h.r.0 + h.r.2 <= v.w + 0.1
                        && h.r.1 + h.r.3 <= v.h,
                    "{page} {}",
                    h.id
                );
                let top = v
                    .hits
                    .iter()
                    .rev()
                    .find(|t| t.r.has(h.r.cx(), h.r.cy()))
                    .unwrap();
                assert_eq!(top.id, h.id, "{page} overlapping actions");
            }
            #[cfg(feature = "verification")]
            if let Some(dir) = std::env::var_os("LUMA_PANEL_SHOTS") {
                v.canvas
                    .capture(
                        &std::path::PathBuf::from(dir).join(format!("{page}-{key}-{scale}.png")),
                    )
                    .unwrap();
            }
        }
    }
}
