//! Festival names and official work schedules are independent, even on the same date.
mod dates;
mod schedule;
use chrono::{Datelike, NaiveDate, Weekday};
pub use schedule::{duty, Duty};

const FESTIVALS: [&str; 10] = [
    "除夕",
    "春节",
    "元宵节",
    "清明节",
    "端午节",
    "七夕节",
    "中元节",
    "中秋节",
    "重阳节",
    "冬至",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Holiday {
    pub name: &'static str,
    pub also: Option<&'static str>,
}

impl Holiday {
    pub fn label(self) -> &'static str {
        if self.also.is_some() {
            "双节"
        } else {
            self.name
        }
    }
}

pub fn on(date: NaiveDate) -> Option<Holiday> {
    let code = (date.month() * 100 + date.day()) as u16;
    let solar = match code {
        101 => Some("元旦"),
        214 => Some("情人节"),
        308 => Some("妇女节"),
        312 => Some("植树节"),
        501 => Some("劳动节"),
        504 => Some("青年节"),
        508..=514 if date.weekday() == Weekday::Sun => Some("母亲节"),
        601 => Some("儿童节"),
        615..=621 if date.weekday() == Weekday::Sun => Some("父亲节"),
        701 => Some("建党节"),
        801 => Some("建军节"),
        910 => Some("教师节"),
        1001 => Some("国庆节"),
        1224 => Some("平安夜"),
        1225 => Some("圣诞节"),
        _ => None,
    };
    let traditional = dates::DATES
        .get((date.year() - dates::FIRST_YEAR) as usize)
        .and_then(|row| row.iter().position(|&n| n == code))
        .map(|index| FESTIVALS[index]);
    match (traditional, solar) {
        (Some(name), also) => Some(Holiday { name, also }),
        (None, Some(name)) => Some(Holiday { name, also: None }),
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn day(s: &str) -> Option<Holiday> {
        on(s.parse().unwrap())
    }

    #[test]
    fn moving_holidays_and_leap_months() {
        for (date, name) in [
            ("2026-02-16", "除夕"),
            ("2026-02-17", "春节"),
            ("2026-03-03", "元宵节"),
            ("2026-04-05", "清明节"),
            ("2026-06-19", "端午节"),
            ("2026-09-25", "中秋节"),
            ("2026-12-22", "冬至"),
            ("2027-02-06", "春节"),
            ("2027-09-15", "中秋节"),
            ("2028-04-04", "清明节"),
            ("2028-05-28", "端午节"),
        ] {
            assert_eq!(day(date).unwrap().name, name, "{date}");
        }
        // The fifth lunar month repeats in 2028.
        assert_eq!(day("2028-06-27"), None);
        assert_eq!(day("2027-02-17"), None);
    }

    #[test]
    fn fixed_weekday_and_coincident_festivals() {
        assert_eq!(day("2026-05-10").unwrap().name, "母亲节");
        assert_eq!(day("2026-06-21").unwrap().name, "父亲节");
        assert_eq!(day("2027-05-09").unwrap().name, "母亲节");
        assert_eq!(day("2027-01-01").unwrap().name, "元旦");
        let both = day("2020-10-01").unwrap();
        assert_eq!(both.label(), "双节");
        assert_eq!((both.name, both.also), ("中秋节", Some("国庆节")));
        assert_eq!(day("2022-09-10").unwrap().also, Some("教师节"));
        assert_eq!(day("1899-01-01").unwrap().name, "元旦");
        assert_eq!(day("2200-02-10"), None);
    }

    #[test]
    fn all_rows_have_valid_ordered_dates() {
        for (i, row) in dates::DATES.iter().enumerate() {
            let year = dates::FIRST_YEAR + i as i32;
            let days = row.map(|md| {
                NaiveDate::from_ymd_opt(year, u32::from(md / 100), u32::from(md % 100)).unwrap()
            });
            assert!(days.windows(2).all(|pair| pair[0] < pair[1]));
            assert_eq!((days[1] - days[0]).num_days(), 1);
            assert_eq!((days[2] - days[1]).num_days(), 14);
            assert_eq!(days[3].month(), 4);
            assert_eq!(days[9].month(), 12);
        }
    }
}
