mod audio;
mod bluetooth;
pub(crate) use bluetooth::connected_classic;
mod displays;
mod hotspot;
mod power;
#[cfg(test)]
mod tests;
mod wifi;
use super::{
    live::{Apartment, Publisher},
    pipes::Helper,
};
use serde_json::Value;
use std::sync::mpsc::Receiver;
pub(super) fn serve(
    key: Helper,
    commands: &Receiver<String>,
    notify: &Publisher,
    retired: &std::sync::atomic::AtomicBool,
) -> bool {
    use Helper::*;
    if !matches!(key, Audio | Power | Hotspot | Displays | Wifi | Bluetooth) {
        return false;
    }
    let Ok(_apartment) = Apartment::start() else {
        return false;
    };
    let _subscription = (key == Power).then(power::Subscription::new);
    let mut bt = bluetooth::Bluetooth::default();
    let mut audio = audio::Audio::default();
    for line in commands {
        if retired.load(std::sync::atomic::Ordering::Acquire) {
            break;
        }
        let req = serde_json::from_str(&line).unwrap_or(Value::Null);
        let reply = match key {
            Wifi => wifi::run(&req),
            Bluetooth => bt.run(&req),
            Power => power::run(&req),
            Displays => displays::run(&req),
            Hotspot => hotspot::run(&line),
            Audio => audio.run(&line, &req),
            _ => unreachable!(),
        };
        notify(reply);
    }
    true
}
