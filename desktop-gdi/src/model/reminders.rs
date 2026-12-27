//! Calendar appointments use a fixed instant; dates in the panel follow Windows local time.
use chrono::{Local, NaiveDate, NaiveTime, TimeZone};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reminder {
    pub at: i64,
    pub title: String,
}

pub fn relative(day: NaiveDate, today: NaiveDate) -> String {
    match (day - today).num_days() {
        0 => "今天".into(),
        n if n > 0 => format!("{n} 天后"),
        n => format!("{} 天前", -n),
    }
}

/// Today offers the next useful times, never a time on a different day.
/// Keep future calendar dates predictable and leave manual input untouched.
pub fn quick_times(day: NaiveDate, now: chrono::NaiveDateTime) -> Vec<String> {
    use chrono::{TimeDelta, Timelike};
    if day < now.date() {
        return Vec::new();
    }
    if day > now.date() {
        return ["09:00", "12:00", "18:00"].map(String::from).to_vec();
    }
    let minute = now.hour() * 60 + now.minute();
    let mut result = Vec::with_capacity(3);
    for offset in [10, 30, 60] {
        let Some(next) = now.checked_add_signed(TimeDelta::minutes(offset)) else {
            break;
        };
        if next.date() != day {
            if minute < 1439 && result.last().is_none_or(|s| s != "23:59") {
                result.push("23:59".to_owned());
            }
            break;
        }
        result.push(next.format("%H:%M").to_string());
    }
    result
}

impl Reminder {
    pub fn new(day: &str, time: &str, title: &str, now: i64) -> Result<Self, &'static str> {
        let title = title.trim();
        if title.is_empty() || title.chars().count() > 48 || title.chars().any(char::is_control) {
            return Err("请填写 1 至 48 个字的事项");
        }
        let date = NaiveDate::parse_from_str(day, "%Y-%m-%d").map_err(|_| "请选择有效日期")?;
        let mut time = time.trim().replace('：', ":");
        if (3..=4).contains(&time.len()) && time.bytes().all(|b| b.is_ascii_digit()) {
            time.insert(time.len() - 2, ':');
        }
        let clock =
            NaiveTime::parse_from_str(&time, "%H:%M").map_err(|_| "请用 24 小时制，例如 09:30")?;
        let at = Local
            .from_local_datetime(&date.and_time(clock))
            .earliest()
            .ok_or("此时间在本地时区不存在")?
            .timestamp_millis();
        if at <= now {
            return Err("请选择晚于当前时间的时刻");
        }
        Ok(Self {
            at,
            title: title.to_owned(),
        })
    }

    pub fn view(&self) -> Value {
        let Some(local) = Local.timestamp_millis_opt(self.at).single() else {
            return Value::Null;
        };
        json!({"at":self.at,"title":self.title,"day":local.format("%Y-%m-%d").to_string(),"time":local.format("%H:%M").to_string()})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_past_or_next_day_shortcuts_at_the_end_of_day() {
        let day = NaiveDate::from_ymd_opt(2032, 12, 31).unwrap();
        let at = |h, m| day.and_hms_opt(h, m, 47).unwrap();
        assert_eq!(quick_times(day, at(16, 0)), ["16:10", "16:30", "17:00"]);
        assert_eq!(quick_times(day, at(23, 35)), ["23:45", "23:59"]);
        assert_eq!(quick_times(day, at(23, 49)), ["23:59"]);
        assert_eq!(quick_times(day, at(23, 58)), ["23:59"]);
        assert!(quick_times(day, at(23, 59)).is_empty());
        assert!(quick_times(day.pred_opt().unwrap(), at(8, 30)).is_empty());
        assert_eq!(
            quick_times(day.succ_opt().unwrap(), at(23, 59)),
            ["09:00", "12:00", "18:00"]
        );
    }

    #[test]
    fn local_calendar_dates_not_elapsed_hours() {
        let day = |s| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        let t = day("2024-02-28");
        assert_eq!(relative(t, t), "今天");
        assert_eq!(relative(day("2024-03-01"), t), "2 天后");
        assert_eq!(relative(day("2025-12-31"), day("2026-01-01")), "1 天前");
    }
    #[test]
    fn local_input_is_checked_and_round_trips() {
        let make = |s| Reminder::new("2032-02-29", s, " 例会 ", 0);
        let r = make("930").unwrap();
        assert_eq!(make("09：30").unwrap(), r);
        assert_eq!(r.view()["time"], "09:30");
        assert_eq!(r.title, "例会");
        assert!(make("24:00").is_err() && make("10:80").is_err());
        assert!(Reminder::new("2032-02-29", "09:30", "事项", r.at).is_err());
        assert!(Reminder::new("2031-02-29", "09:30", "事项", 0).is_err());
        assert!(Reminder::new("2032-02-29", "09:30", " ", 0).is_err());
    }
}
