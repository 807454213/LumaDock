//! In-memory interval timer, independent of the wall clock and scheduled shutdown.
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use std::time::Instant;

pub fn now_ms() -> u64 {
    static ORIGIN: LazyLock<Instant> = LazyLock::new(Instant::now);
    ORIGIN.elapsed().as_millis() as u64
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    Ready,
    Running(u64),
    Paused(u64),
    Finished,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Countdown {
    pub seconds: u64,
    pub phase: Phase,
}

impl Default for Countdown {
    fn default() -> Self {
        Self {
            seconds: 300,
            phase: Phase::Ready,
        }
    }
}

impl Countdown {
    pub fn left(self, now: u64) -> u64 {
        match self.phase {
            Phase::Ready => self.seconds * 1000,
            Phase::Running(end) => end.saturating_sub(now),
            Phase::Paused(ms) => ms,
            Phase::Finished => 0,
        }
    }
    pub fn active(self) -> bool {
        self.phase != Phase::Ready
    }
    pub fn can_extend(self, now: u64) -> bool {
        self.seconds <= 5999 - 60
            && (matches!(self.phase, Phase::Paused(_))
                || matches!(self.phase, Phase::Running(end) if end > now))
    }
    pub fn apply(&mut self, action: &str, now: u64) -> bool {
        use Phase::*;
        match (self.phase, action) {
            (Ready, "min+" | "min-" | "sec+" | "sec-") => {
                let delta = match action {
                    "min+" => 60,
                    "min-" => -60,
                    "sec+" => 1,
                    _ => -1,
                };
                self.seconds = self.seconds.saturating_add_signed(delta).clamp(1, 5999);
            }
            (Ready, "1" | "5" | "15" | "25") => self.seconds = action.parse::<u64>().unwrap() * 60,
            (Ready | Finished, "start") => self.phase = Running(now + self.seconds * 1000),
            (Running(end), "pause") if now < end => self.phase = Paused(end - now),
            (Paused(ms), "resume") => self.phase = Running(now + ms),
            (_, "reset") => self.phase = Ready,
            (Running(end), _) if now >= end => self.phase = Finished,
            (Running(end), "extend") if self.can_extend(now) => {
                self.seconds += 60;
                self.phase = Running(end.saturating_add(60_000));
            }
            (Paused(left), "extend") if self.can_extend(now) => {
                self.seconds += 60;
                self.phase = Paused(left + 60_000);
            }
            _ => return false,
        }
        true
    }
}

pub fn clock(ms: u64) -> String {
    let seconds = ms.div_ceil(1000);
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pause_resume_delay_and_repeat() {
        let mut c = Countdown::default();
        assert!(c.apply("1", 0));
        assert!(c.apply("start", 10));
        assert!(!c.apply("25", 20));
        assert_eq!(clock(c.left(11)), "01:00");
        assert!(c.apply("pause", 1350));
        assert_eq!(c.left(80000), 58660);
        assert!(c.apply("resume", 80000));
        assert_eq!(clock(c.left(138659)), "00:01");
        assert!(!c.apply("tick", 138659));
        assert!(c.apply("tick", 150000));
        assert_eq!(c.phase, Phase::Finished);
        assert!(!c.apply("tick", 150001));
        assert!(c.apply("start", 150002));
        assert_eq!(c.left(150002), 60000);
        assert!(c.apply("reset", 150003));
        assert!(!c.active());
        assert!(!c.apply("tick", 300000));
    }
    #[test]
    fn extend_preserves_fractional_time_and_does_not_resume() {
        let mut c = Countdown::default();
        assert!(!c.apply("extend", 0));
        c.apply("1", 0);
        c.apply("start", 9);
        assert!(c.apply("extend", 659));
        assert_eq!(c.left(659), 119_350);
        c.apply("pause", 1_009);
        assert!(c.apply("extend", 99_000));
        assert_eq!(c.phase, Phase::Paused(179_000));
        c.apply("resume", 100_000);
        assert!(!c.apply("tick", 278_999));
        assert!(c.apply("tick", 279_000));
        assert!(!c.apply("extend", 279_001));
        assert_eq!(c.phase, Phase::Finished);
    }

    #[test]
    fn extend_respects_the_limit_and_cancel_wins_at_deadline() {
        let mut c = Countdown {
            seconds: 5939,
            phase: Phase::Ready,
        };
        c.apply("start", 0);
        assert!(c.apply("extend", 1));
        assert!(!c.apply("extend", 2));
        assert_eq!(c.seconds, 5999);
        assert!(c.apply("reset", 5_999_000));
        assert_eq!(c.phase, Phase::Ready);
        assert!(!c.apply("tick", 6_000_000));
    }

    #[test]
    fn bounds_and_invalid_transitions() {
        let mut c = Countdown::default();
        for _ in 0..105 {
            c.apply("min+", 0);
        }
        assert_eq!(clock(c.left(0)), "99:59");
        for _ in 0..105 {
            c.apply("min-", 0);
        }
        assert_eq!(clock(c.left(0)), "00:01");
        assert!(!c.apply("resume", 0));
        assert!(!c.apply("shutdown", 0));
    }
}
