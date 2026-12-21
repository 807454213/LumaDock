use super::*;
use serde_json::json;
use std::{
    io::Write,
    os::windows::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
};

fn original(key: Helper, line: &str) -> Value {
    let mut child = Command::new(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../native")
            .join(key.program()),
    )
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .creation_flags(0x08000000)
    .spawn()
    .unwrap();
    writeln!(child.stdin.take().unwrap(), "{line}").unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    serde_json::from_slice(&output.stdout).unwrap()
}
fn compare(key: Helper, line: &str, fields: &[&str]) {
    let old = original(key, line);
    let (tx, rx) = std::sync::mpsc::channel();
    tx.send(line.to_string()).unwrap();
    drop(tx);
    let (otx, orx) = std::sync::mpsc::channel();
    let notify: Publisher = std::sync::Arc::new(move |v| otx.send(v).unwrap());
    assert!(serve(key, &rx, &notify, &Default::default()));
    let new = orx.try_recv().unwrap();
    for &k in fields {
        assert!(new[k] == old[k], "{key:?} field mismatch {k}");
    }
    for k in ["items", "inputs", "sessions"] {
        if let Some(list) = old[k].as_array() {
            let got = new[k].as_array().expect("missing list");
            eprintln!("{key:?} {k}: {} -> {}", list.len(), got.len());
            assert_eq!(list.len(), got.len());
            for row in list {
                let r = got
                    .iter()
                    .find(|r| r["id"] == row["id"])
                    .expect("missing ID");
                for k in [
                    "name",
                    "active",
                    "muted",
                    "value",
                    "primary",
                    "writable",
                    "method",
                    "internal",
                    "paired",
                    "connected",
                    "kind",
                    "canConnect",
                    "canPair",
                    "canDisconnect",
                    "security",
                    "saved",
                    "secure",
                    "needsPassword",
                    "unsupported",
                ] {
                    assert!(r[k] == row[k], "{key:?} item field mismatch {k}");
                }
            }
        }
    }
}
#[test]
#[ignore = "local hardware read-only comparison"]
fn system_readback_devices() {
    compare(Helper::Displays, r#"{"action":"list"}"#, &["error"]);
    compare(
        Helper::Power,
        r#"{"action":"list"}"#,
        &[
            "schemeId",
            "scheme",
            "profile",
            "mode",
            "plans",
            "saver",
            "threshold",
            "ac",
            "percent",
        ],
    );
    compare(
        Helper::Hotspot,
        "status",
        &["error", "enabled", "clients", "available", "busy"],
    );
    for page in ["output", "input", "mixer"] {
        compare(
            Helper::Audio,
            &json!({"action":"list","page":page}).to_string(),
            &["error", "inputError", "mixerError"],
        );
    }
}
#[test]
#[ignore = "interactive hardware: local device lists only, no scan or connection"]
fn system_readback_bluetooth() {
    compare(Helper::Bluetooth, r#"{"action":"list"}"#, &["error"]);
}
#[test]
#[ignore = "interactive hardware: local WLAN list, no scan or connection"]
fn system_readback_wifi() {
    compare(Helper::Wifi, r#"{"action":"list"}"#, &["error"]);
}
#[test]
fn no_input_stream_without_explicit_peak_request() {
    let mut a = audio::Audio::default();
    assert_eq!(a.run("peak", &Value::Null), -1);
    assert_eq!(a.run("stop-peak", &Value::Null), true);
    assert_eq!(hotspot::run("toggle")["available"], false);
}
