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
