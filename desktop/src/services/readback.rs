//! Optional local parity check. Query both implementations without asking for
//! radio access, sending transport commands or exposing device names/titles.
use super::pipes::{Helper, Hub, Outcome};
use serde_json::Value;
use std::{
    collections::HashMap,
    io::Write,
    os::windows::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

fn control_snapshot(root: &Path) -> Vec<Value> {
    let mut child = Command::new(root.join("Controls.exe"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"get\nradios\n")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let values = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|v| serde_json::from_str::<Value>(v.trim_start_matches('\u{feff}')).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(values.len(), 2);
    values
}
#[test]
#[ignore = "needs an interactive Windows session and the built system helpers"]
fn system_readback() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../native");
    let baseline = control_snapshot(&root);
    let mut services = Hub::new(root.clone(), std::ptr::null_mut());
    let requests = [
        (Helper::Controls, "radio radios"),
        (Helper::Controls, "av get"),
        (Helper::Media, "status"),
        (Helper::Windows, "list"),
        (Helper::Windows, "foreground"),
        (Helper::Windows, "front-frame"),
        (Helper::Windows, "trash-info"),
    ];
    for (key, cmd) in requests {
        services.ask(key, cmd.to_string(), 14000, cmd);
    }
    let start = Instant::now();
    let mut got = HashMap::new();
    while got.len() != requests.len() {
        assert!(start.elapsed().as_secs() < 18);
        for response in services.poll() {
            match response {
                Outcome::Reply(cmd, Some(v)) => {
                    got.insert(cmd, v);
                }
                Outcome::Reply(cmd, None) => panic!("no response from {cmd}"),
                Outcome::Lost(h) => panic!("worker exited during readback: {h:?}"),
                Outcome::Notification(_, _) => {}
            }
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert!(got["status"].is_object());
    assert!(got["list"].is_array());
    assert!(got["foreground"].is_string());
    assert!(got["front-frame"].is_object() || got["front-frame"].is_null());
    assert!(got["trash-info"].is_null() || got["trash-info"]["count"].is_number());
    let after = control_snapshot(&root);
    for (idx, cmd, name) in [
        (0, "av get", "volume"),
        (0, "av get", "muted"),
        (1, "radio radios", "wifi"),
        (1, "radio radios", "bluetooth"),
    ] {
        // A user may have switched their endpoint or volume during the sample.
        if baseline[idx][name] == after[idx][name] {
            assert!(baseline[idx][name] == got[cmd][name], "mismatch in {name}");
        }
    }
    // The listener must accept EOF without a final request or a periodic poll.
    let exit = Instant::now();
    drop(services);
    assert!(exit.elapsed() < Duration::from_secs(4));
}
