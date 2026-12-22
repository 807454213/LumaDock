//! Mainland China, State Council General Office annual notices and amendments.
//! Dates cross-checked against chinese-days 2.0.0 and chinesecalendar 1.12.1.
//! Include expressly linked weekends (与周末连休), but never infer a holiday
//! from a festival name or an adjacent weekend. Split New Year at Dec 31.
use chrono::{Datelike, NaiveDate};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Duty {
    Rest,
    Work,
}

// Inclusive MMDD ranges, then individual make-up workdays. Update only after
// publication of 国务院办公厅关于…年部分节假日安排的通知 (including prior December).
type Plan = (&'static [(u16, u16)], &'static [u16]);

#[rustfmt::skip]
fn plan(year: i32) -> Plan {
    match year {
        2004 => (&[(101, 101), (122, 128), (501, 507), (1001, 1007)], &[117, 118, 508, 509, 1009, 1010]),
        2005 => (&[(101, 103), (209, 215), (501, 507), (1001, 1007)], &[205, 206, 430, 508, 1008, 1009]),
        2006 => (&[(101, 103), (129, 204), (501, 507), (1001, 1007)], &[128, 205, 429, 430, 930, 1008, 1230, 1231]),
        2007 => (&[(101, 103), (218, 224), (501, 507), (1001, 1007), (1230, 1231)], &[217, 225, 428, 429, 929, 930, 1229]),
        2008 => (&[(101, 101), (206, 212), (404, 406), (501, 503), (607, 609), (913, 915), (929, 1005)], &[202, 203, 504, 927, 928]),
        2009 => (&[(101, 103), (125, 131), (404, 406), (501, 503), (528, 530), (1001, 1008)], &[104, 124, 201, 531, 927, 1010]),
        2010 => (&[(101, 103), (213, 219), (403, 405), (501, 503), (614, 616), (922, 924), (1001, 1007)], &[220, 221, 612, 613, 919, 925, 926, 1009]),
        2011 => (&[(101, 103), (202, 208), (403, 405), (430, 502), (604, 606), (910, 912), (1001, 1007)], &[130, 212, 402, 1008, 1009, 1231]),
        2012 => (&[(101, 103), (122, 128), (402, 404), (429, 501), (622, 624), (930, 1007)], &[121, 129, 331, 401, 428, 929]),
        2013 => (&[(101, 103), (209, 215), (404, 406), (429, 501), (610, 612), (919, 921), (1001, 1007)], &[105, 106, 216, 217, 407, 427, 428, 608, 609, 922, 929, 1012]),
        2014 => (&[(101, 101), (131, 206), (405, 407), (501, 503), (531, 602), (906, 908), (1001, 1007)], &[126, 208, 504, 928, 1011]),
        2015 => (&[(101, 103), (218, 224), (405, 406), (501, 503), (620, 622), (903, 905), (927, 927), (1001, 1007)], &[104, 215, 228, 906, 1010]),
        2016 => (&[(101, 103), (207, 213), (402, 404), (501, 502), (609, 611), (915, 917), (1001, 1007)], &[206, 214, 612, 918, 1008, 1009]),
        2017 => (&[(101, 102), (127, 202), (402, 404), (429, 501), (528, 530), (1001, 1008), (1230, 1231)], &[122, 204, 401, 527, 930]),
        2018 => (&[(101, 101), (215, 221), (405, 407), (429, 501), (616, 618), (922, 924), (1001, 1007), (1230, 1231)], &[211, 224, 408, 428, 929, 930, 1229]),
        2019 => (&[(101, 101), (204, 210), (405, 407), (501, 504), (607, 609), (913, 915), (1001, 1007)], &[202, 203, 428, 505, 929, 1012]),
        2020 => (&[(101, 101), (124, 202), (404, 406), (501, 505), (625, 627), (1001, 1008)], &[119, 426, 509, 628, 927, 1010]),
        2021 => (&[(101, 103), (211, 217), (403, 405), (501, 505), (612, 614), (919, 921), (1001, 1007)], &[207, 220, 425, 508, 918, 926, 1009]),
        2022 => (&[(101, 103), (131, 206), (403, 405), (430, 504), (603, 605), (910, 912), (1001, 1007), (1231, 1231)], &[129, 130, 402, 424, 507, 1008, 1009]),
        2023 => (&[(101, 102), (121, 127), (405, 405), (429, 503), (622, 624), (929, 1006), (1230, 1231)], &[128, 129, 423, 506, 625, 1007, 1008]),
        2024 => (&[(101, 101), (210, 217), (404, 406), (501, 505), (608, 610), (915, 917), (1001, 1007)], &[204, 218, 407, 428, 511, 914, 929, 1012]),
        2025 => (&[(101, 101), (128, 204), (404, 406), (501, 505), (531, 602), (1001, 1008)], &[126, 208, 427, 928, 1011]),
        2026 => (&[(101, 103), (215, 223), (404, 406), (501, 505), (619, 621), (925, 927), (1001, 1007)], &[104, 214, 228, 509, 920, 1010]),
        2027 => (&[(101, 103), (205, 213), (403, 405), (501, 505), (609, 609), (915, 915), (1001, 1007)], &[131, 214, 508, 926, 1009]),
        _ => (&[], &[]),
    }
}

pub fn duty(date: NaiveDate) -> Option<Duty> {
    let (breaks, shifts) = plan(date.year());
    let code = (date.month() * 100 + date.day()) as u16;
    if shifts.contains(&code) {
        Some(Duty::Work)
    } else if breaks
        .iter()
        .any(|&(start, end)| (start..=end).contains(&code))
    {
        Some(Duty::Rest)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{duty, plan, Duty::*, NaiveDate};
    use chrono::{Datelike, Weekday};

    fn date(year: i32, code: u16) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, (code / 100).into(), (code % 100).into()).unwrap()
    }

    #[test]
    fn schedules_have_ordered_real_dates_without_conflicts() {
        for year in 2004..=2027 {
            let (breaks, shifts) = plan(year);
            assert!(!breaks.is_empty() && !shifts.is_empty());
            assert!(breaks.windows(2).all(|w| w[0].1 < w[1].0));
            assert!(shifts.windows(2).all(|w| w[0] < w[1]));
            for &(start, end) in breaks {
                assert!(date(year, start) <= date(year, end));
                for day in date(year, start)
                    .iter_days()
                    .take_while(|&d| d <= date(year, end))
                {
                    assert_eq!(duty(day), Some(Rest), "{day}");
                }
            }
            for &code in shifts {
                let day = date(year, code);
                assert!(
                    matches!(day.weekday(), Weekday::Sat | Weekday::Sun),
                    "{day}"
                );
                assert_eq!(duty(day), Some(Work), "{day}");
            }
        }
    }

    #[test]
    fn annual_notices_and_special_changes() {
        for (year, off, work) in [(2026, 33, 6), (2027, 29, 5)] {
            let days = date(year, 101).iter_days().take_while(|d| d.year() == year);
            assert_eq!(days.clone().filter(|&d| duty(d) == Some(Rest)).count(), off);
            assert_eq!(days.filter(|&d| duty(d) == Some(Work)).count(), work);
        }
        for (y, code) in [
            (2011, 605),
            (2015, 905),
            (2020, 201),
            (2020, 202),
            (2023, 1230),
            (2023, 1231),
            (2024, 101),
            (2025, 131),
            (2025, 201),
            (2026, 223),
            (2027, 205),
            (2027, 213),
        ] {
            assert_eq!(duty(date(y, code)), Some(Rest));
        }
        for code in [131, 214, 508, 926, 1009] {
            assert_eq!(duty(date(2027, code)), Some(Work));
        }
    }

    #[test]
    fn festivals_weekends_and_unannounced_years_are_independent() {
        let valentine = date(2027, 214);
        assert_eq!(super::super::on(valentine).unwrap().name, "情人节");
        assert_eq!(duty(valentine), Some(Work));
        assert_eq!(duty(date(2024, 209)), None); // Encouraged leave only
        assert_eq!(duty(date(2027, 220)), None); // Lantern Festival on Saturday
        assert_eq!(duty(date(2027, 221)), None);
        assert_eq!(duty(date(2027, 610)), None);
        assert_eq!(duty(date(2100, 1001)), None);
        assert_eq!(duty(date(1900, 101)), None);
    }
}
