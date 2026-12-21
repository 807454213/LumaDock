//! A helper has one generation at a time. A delayed event/reply from an older
//! process must never complete work in its replacement.
use crate::platform::WAKE;
use serde_json::Value;
use std::{
    collections::{HashMap, VecDeque},
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::{self, Receiver, SyncSender},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::HWND, System::Threading::CREATE_NO_WINDOW, UI::WindowsAndMessaging::PostMessageW,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Helper {
    Windows,
    Controls,
    Audio,
    Displays,
    Power,
    Wifi,
    Bluetooth,
    Media,
    Cloud,
    Hotspot,
}
impl Helper {
    pub fn program(self) -> &'static str {
        use Helper::*;
        match self {
            Windows => "WindowHost.exe",
            Controls => "Controls.exe",
            Audio => "Audio.exe",
            Displays => "Displays.exe",
            Power => "PowerMode.exe",
            Wifi => "Wifi.exe",
            Bluetooth => "Bluetooth.exe",
            Media | Cloud => "Media.exe",
            Hotspot => "Hotspot.exe",
        }
    }
    fn args(self) -> &'static [&'static str] {
        match self {
            Self::Controls => &["--dual"],
            Self::Windows | Self::Media => &["--watch"],
            _ => &[],
        }
    }
    fn idle(self) -> Option<Duration> {
        let ms = match self {
            Self::Windows | Self::Controls | Self::Media => return None,
            // The UI re-reads these every 1.6–5 s. Release worker apartments
            // after the next missed poll, retaining BLE discovery for pairing.
            Self::Displays | Self::Cloud | Self::Hotspot => 6500,
            Self::Audio => 3500,
            Self::Power => 6000,
            Self::Wifi => 3500,
            Self::Bluetooth => 45000,
        };
        Some(Duration::from_millis(ms))
    }
}

pub enum Outcome<T> {
    Reply(T, Option<Value>),
    Notification(Helper, Value),
    Lost(Helper),
}
struct Pending<T> {
    id: u64,
    audio: bool,
    deadline: Instant,
    token: T,
}
type Wire = (Helper, u64, Option<Value>);

// Workers that own a Win32 queue sleep in GetMessage. Wake them on sends
// and on EOF. If they are still starting, they drain the queue before waiting.
struct Sender {
    retired: Arc<AtomicBool>,
    tx: Option<SyncSender<String>>,
    thread: Arc<AtomicU32>,
}
impl Sender {
    fn wake(&self) {
        let id = self.thread.load(Ordering::SeqCst);
        if id != 0 {
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::PostThreadMessageW(id, 0, 0, 0);
            }
        }
    }
    fn try_send(&self, line: String) -> std::result::Result<(), mpsc::TrySendError<String>> {
        self.tx.as_ref().unwrap().try_send(line)?;
        self.wake();
        Ok(())
    }
}
impl Drop for Sender {
    fn drop(&mut self) {
        self.retired.store(true, Ordering::Release);
        self.tx.take();
        self.wake();
    }
}
struct Pipe<T> {
    generation: u64,
    writer: Sender,
    worker: thread::JoinHandle<()>,
    pending: VecDeque<Pending<T>>,
    last: Instant,
    failures: u8,
}
pub struct Hub<T> {
    root: PathBuf,
    wake: isize,
    tx: mpsc::Sender<Wire>,
    rx: Receiver<Wire>,
    live: HashMap<Helper, Pipe<T>>,
    cooldown: HashMap<Helper, Instant>,
    retired: Vec<(Helper, bool, thread::JoinHandle<()>)>,
    done: VecDeque<Outcome<T>>,
    serial: u64,
}

fn spawn(
    root: &Path,
    key: Helper,
    generation: u64,
    wake: isize,
    tx: mpsc::Sender<Wire>,
) -> (Sender, thread::JoinHandle<()>) {
    let exe = root.join(key.program());
    let (tx_cmd, commands) = mpsc::sync_channel::<String>(48);
    let thread_id = Arc::new(AtomicU32::new(0));
    let retired = Arc::new(AtomicBool::new(false));
    let writer = Sender {
        retired: retired.clone(),
        tx: Some(tx_cmd),
        thread: thread_id.clone(),
    };
    let worker = thread::spawn(move || {
        let report = move |value: Option<Value>| {
            if tx.send((key, generation, value)).is_ok() {
                unsafe {
                    PostMessageW(wake as HWND, WAKE, 0, 0);
                }
            }
        };
        // The tag/generation checks below also cover in-process replies.
        // A service can give up *before* consuming a request, never replay
        // an operation that may have been accepted by the OS.
        if !crate::switch("--compat-helpers") {
            let notify: super::live::Publisher = std::sync::Arc::new({
                let report = report.clone();
                move |data| report(Some(data))
            });
            match key {
                Helper::Windows
                    if crate::platform::observer::serve(&commands, notify.clone(), &thread_id) =>
                {
                    thread_id.store(0, Ordering::SeqCst);
                    report(None);
                    return;
                }
                Helper::Controls => {
                    super::controls::serve(commands, notify);
                    report(None);
                    return;
                }
                Helper::Media | Helper::Cloud
                    if super::transport::serve(&commands, notify.clone(), key == Helper::Media) =>
                {
                    report(None);
                    return;
                }
                _ if super::devices::serve(key, &commands, &notify, &retired) => {
                    report(None);
                    return;
                }
                _ => {}
            }
        }
        let Ok(mut child) = Command::new(exe)
            .args(key.args())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
        else {
            report(None);
            return;
        };
        let mut input = child.stdin.take().unwrap();
        let output = child.stdout.take().unwrap();
        let reader = thread::spawn(move || {
            for line in BufReader::new(output).lines() {
                let Ok(line) = line else { break };
                if line.len() > 16 * 1024 * 1024 {
                    break;
                }
                let Ok(data) = serde_json::from_str::<Value>(line.trim_start_matches('\u{feff}'))
                else {
                    break;
                };
                report(Some(data));
            }
            report(None);
        });
        // No blocking I/O or native startup on the UI thread.
        while let Ok(line) = commands.recv() {
            if writeln!(input, "{line}").is_err() {
                break;
            }
        }
        drop(input);
        // EOF lets WindowHost remove its AppBar and unhook WinEvents.
        for _ in 0..50 {
            if child.try_wait().ok().flatten().is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        if child.try_wait().ok().flatten().is_none() {
            let _ = child.kill();
        }
        let _ = child.wait();
        let _ = reader.join();
    });
    (writer, worker)
}

impl<T> Hub<T> {
    pub fn new(root: PathBuf, hwnd: HWND) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            root,
            wake: hwnd as isize,
            tx,
            rx,
            live: HashMap::new(),
            cooldown: HashMap::new(),
            retired: Vec::new(),
            done: VecDeque::new(),
            serial: 0,
        }
    }
    pub fn ask(&mut self, key: Helper, line: String, timeout_ms: u64, token: T) {
        let now = Instant::now();
        if line.contains(['\n', '\r', '\0'])
            || line.len() > 1024 * 1024
            // One stalled driver must not create a new thread on every timeout.
            || self.retired.iter().any(|(h,lost,t)| *h==key && *lost && !t.is_finished())
            || self.cooldown.get(&key).is_some_and(|until| *until > now)
        {
            self.done.push_back(Outcome::Reply(token, None));
            return;
        }
        self.serial += 1;
        let id = self.serial;
        let p = self.live.entry(key).or_insert_with(|| {
            let (writer, worker) = spawn(&self.root, key, id, self.wake, self.tx.clone());
            Pipe {
                generation: id,
                writer,
                worker,
                pending: VecDeque::new(),
                last: now,
                failures: 0,
            }
        });
        let audio = key == Helper::Controls && line.starts_with("av ");
        let wire = if key == Helper::Controls {
            format!("{id} {line}")
        } else {
            line
        };
        if p.pending.len() >= 48 || p.writer.try_send(wire).is_err() {
            self.done.push_back(Outcome::Reply(token, None));
            return;
        }
        p.pending.push_back(Pending {
            id,
            audio,
            deadline: now + Duration::from_millis(timeout_ms),
            token,
        });
    }
    pub fn release(&mut self, key: Helper) {
        if self.live.get(&key).is_some_and(|p| p.pending.is_empty()) {
            self.close(key, false);
        }
    }
    pub fn stop(&mut self, key: Helper) {
        self.close(key, false);
    }
    fn close(&mut self, key: Helper, lost: bool) {
        let Some(p) = self.live.remove(&key) else {
            return;
        };
        drop(p.writer);
        self.retired.push((key, lost, p.worker));
        if lost {
            self.cooldown
                .insert(key, Instant::now() + Duration::from_millis(1500));
            self.done.push_back(Outcome::Lost(key));
        }
        for q in p.pending {
            self.done.push_back(Outcome::Reply(q.token, None));
        }
    }
    fn receive(&mut self, key: Helper, generation: u64, data: Option<Value>) {
        let Some(p) = self
            .live
            .get_mut(&key)
            .filter(|p| p.generation == generation)
        else {
            return;
        };
        let Some(mut v) = data else {
            self.close(key, true);
            return;
        };
        if v["event"].is_string() {
            self.done.push_back(Outcome::Notification(key, v));
            return;
        }
        let tagged = key == Helper::Controls;
        let pos = if tagged {
            p.pending.iter().position(|q| v["id"] == q.id)
        } else {
            Some(0)
        };
        let Some(q) = pos.and_then(|i| p.pending.remove(i)) else {
            return;
        };
        if q.audio {
            p.failures = 0;
        }
        p.last = Instant::now();
        let value = if tagged { v["result"].take() } else { v };
        self.done.push_back(Outcome::Reply(q.token, Some(value)));
    }
    pub fn poll(&mut self) -> VecDeque<Outcome<T>> {
        while let Ok((h, g, v)) = self.rx.try_recv() {
            self.receive(h, g, v);
        }
        let now = Instant::now();
        let mut stale = Vec::new();
        for (&key, p) in &mut self.live {
            if p.pending.is_empty()
                && key
                    .idle()
                    .is_some_and(|age| now.duration_since(p.last) >= age)
            {
                stale.push((key, false));
                continue;
            }
            while let Some(i) = p.pending.iter().position(|q| now >= q.deadline) {
                // Permission prompts never cancel the AV lane. A missing reply
                // on an untagged pipe must retire the whole generation.
                if key != Helper::Controls {
                    stale.push((key, true));
                    break;
                }
                let q = p.pending.remove(i).unwrap();
                self.done.push_back(Outcome::Reply(q.token, None));
                if q.audio {
                    p.failures += 1;
                    if p.failures >= 2 {
                        stale.push((key, true));
                        break;
                    }
                }
            }
        }
        for (h, lost) in stale {
            self.close(h, lost);
        }
        self.retired.retain(|(_, _, w)| !w.is_finished());
        std::mem::take(&mut self.done)
    }
}
impl<T> Drop for Hub<T> {
    fn drop(&mut self) {
        for (key, pipe) in self.live.drain() {
            drop(pipe.writer);
            self.retired.push((key, false, pipe.worker));
        }
        // AppBar removal and destruction of an owned DWM thumbnail can
        // synchronously call the shell STA. A blocking join would deadlock.
        let deadline = Instant::now() + Duration::from_secs(3);
        for (_, _, worker) in self.retired.drain(..) {
            crate::platform::finish_service(worker, deadline);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_hung_driver_cannot_spawn_unbounded_workers_or_block_the_audio_lane() {
        let (mut hub, rx) = mock();
        let (tx, wait) = mpsc::channel();
        hub.retired.push((
            Helper::Displays,
            true,
            thread::spawn(move || {
                let _ = wait.recv();
            }),
        ));
        hub.ask(Helper::Displays, "{}".into(), 500, "stale");
        hub.ask(Helper::Controls, "av get".into(), 500, "audio");
        assert!(!hub.live.contains_key(&Helper::Displays));
        assert!(matches!(
            hub.poll().pop_front(),
            Some(Outcome::Reply("stale", None))
        ));
        assert_eq!(rx.recv().unwrap(), "1 av get");
        tx.send(()).unwrap();
    }
    fn mock() -> (Hub<&'static str>, Receiver<String>) {
        let mut hub = Hub::new(PathBuf::new(), std::ptr::null_mut());
        let (tx, rx) = mpsc::sync_channel(20);
        hub.live.insert(
            Helper::Controls,
            Pipe {
                generation: 10,
                writer: Sender {
                    retired: Arc::default(),
                    tx: Some(tx),
                    thread: Arc::default(),
                },
                worker: thread::spawn(|| {}),
                pending: VecDeque::new(),
                last: Instant::now(),
                failures: 0,
            },
        );
        (hub, rx)
    }
    #[test]
    fn independent_audio_and_radio_replies() {
        let (mut h, rx) = mock();
        let key = Helper::Controls;
        h.ask(key, "radio radios".into(), 0, "wireless");
        h.ask(key, "av get".into(), 9000, "audio");
        assert_eq!(rx.recv().unwrap(), "1 radio radios");
        assert_eq!(rx.recv().unwrap(), "2 av get");
        assert!(matches!(
            h.poll().pop_front(),
            Some(Outcome::Reply("wireless", None))
        ));
        h.receive(key, 9, Some(serde_json::json!({"id":2,"result":false})));
        h.receive(key, 10, Some(serde_json::json!({"id":1,"result":false})));
        h.receive(
            key,
            10,
            Some(serde_json::json!({"id":2,"result":{"volume":7}})),
        );
        assert!(
            matches!(h.poll().pop_front(),Some(Outcome::Reply("audio",Some(ref v))) if v["volume"]==7)
        );
        assert!(h.live.contains_key(&key));
    }
    #[test]
    fn rejects_multiline_commands_and_ignores_single_audio_timeout() {
        let (mut h, _rx) = mock();
        h.ask(
            Helper::Controls,
            "av get\nunexpected".into(),
            1000,
            "malformed",
        );
        h.ask(Helper::Controls, "av get".into(), 0, "timeout");
        assert_eq!(h.poll().len(), 2);
        assert!(h.live.contains_key(&Helper::Controls));
        h.ask(Helper::Controls, "av get".into(), 0, "timeout2");
        assert_eq!(h.poll().len(), 2);
        assert!(!h.live.contains_key(&Helper::Controls));
    }
}
