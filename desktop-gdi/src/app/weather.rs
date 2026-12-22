//! Dates belong to the selected city. A day and the seven-day page share
//! one cached forecast, including while a request is in flight.
use super::*;
use crate::services::http;
use chrono::{Days, NaiveDate, Utc};
use chrono_tz::Tz;
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};

#[derive(Default)]
pub(super) struct Weather {
    pending: HashMap<String, Vec<(Reply, Lookup)>>,
    cache: HashMap<String, (Instant, Value)>,
}
enum Lookup {
    Search,
    Day(NaiveDate, i64),
    Week(NaiveDate),
}
fn normalized(c: &Value) -> Option<Value> {
    let name = c["name"]
        .as_str()
        .filter(|s| !s.is_empty() && s.chars().count() <= 150)?;
    let lat = c["lat"].as_f64().filter(|n| n.abs() <= 90.)?;
    let lon = c["lon"].as_f64().filter(|n| n.abs() <= 180.)?;
    let zone = c["zone"]
        .as_str()
        .and_then(|s| s.parse::<Tz>().ok())
        .unwrap_or(Tz::UTC);
    Some(
        json!({"name":name,"lat":lat,"lon":lon,"zone":zone.name(),"region":string(&c["region"]).chars().take(160).collect::<String>()}),
    )
}
fn encode(s: &str) -> String {
    utf8_percent_encode(s, NON_ALPHANUMERIC).to_string()
}
fn read(daily: &Value, day: NaiveDate) -> Value {
    let date = day.to_string();
    let Some(i) = daily["time"]
        .as_array()
        .and_then(|a| a.iter().position(|d| d == &date))
    else {
        return Value::Null;
    };
    let low = &daily["temperature_2m_min"][i];
    let high = &daily["temperature_2m_max"][i];
    if !low.is_number() || !high.is_number() {
        return Value::Null;
    }
    json!({"min":low,"max":high,"code":daily["weather_code"][i]})
}
// Each slot represents a city-local instant. Keep only the five whole hours
// after the current observation, even when the series starts before midnight.
fn next_hours(response: &Value) -> Vec<Value> {
    let now = string(&response["current"]["time"]);
    let hourly = &response["hourly"];
    hourly["time"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(i, v)| {
            let stamp = v.as_str()?;
            if stamp.len() != 16
                || stamp <= now
                || chrono::NaiveDateTime::parse_from_str(stamp, "%Y-%m-%dT%H:%M").is_err()
            {
                return None;
            }
            Some(
                json!({"time":&stamp[11..16],"temperature_2m":hourly["temperature_2m"][i],
                "weather_code":hourly["weather_code"][i],"is_day":hourly["is_day"][i]}),
            )
        })
        .take(5)
        .collect()
}
fn week(start: NaiveDate, response: &Value) -> Value {
    let mut days: Vec<_> = (0..7)
        .map(|i| {
            let date = start + Days::new(i);
            json!({"date":date.to_string(),"weather":read(&response["daily"],date)})
        })
        .collect();
    // No forecast at all should leave a retry action, not seven blank rows.
    if days.iter().all(|row| row["weather"].is_null()) {
        return Value::Null;
    }
    let current = &response["current"];
    if current["temperature_2m"].is_number()
        && string(&current["time"]).get(..10) == Some(string(&days[0]["date"]))
    {
        days[0]["current"] = current.clone();
        days[0]["hours"] = Value::Array(next_hours(response));
    }
    Value::Array(days)
}
fn render(lookup: Lookup, response: &Value) -> Value {
    let daily = &response["daily"];
    match lookup{
        Lookup::Search=>Value::Array(response["results"].as_array().into_iter().flatten().take(8).filter_map(|r|{
            let name=string(&r["name"]);
            let region=[string(&r["admin1"]),string(&r["country"])].into_iter().filter(|s|!s.is_empty()&&*s!=name).collect::<Vec<_>>().join(" · ");
            normalized(&json!({"name":name,"lat":r["latitude"],"lon":r["longitude"],"zone":r["timezone"],"region":region}))
        }).collect()),
        Lookup::Day(date,offset)=>{
            let mut weather=read(daily,date);
            if weather.is_null(){return json!({"message":"所选日期暂无天气资料。"})}
            weather["kind"]=json!(if offset< -7{"历史天气"}else if offset<0{"近期天气"}else{"天气预报"});weather
        }
        Lookup::Week(start)=>week(start,response)
    }
}
struct Request {
    host: &'static str,
    path: String,
    ttl: u64,
    lookup: Lookup,
}
fn build(cmd: &str, arg: &Value, city: &Value) -> std::result::Result<Request, Value> {
    if cmd == "weather-search" {
        let q = string(arg).trim();
        if q.is_empty() || q.chars().count() > 80 {
            return Err(json!([]));
        }
        return Ok(Request {
            host: "geocoding-api.open-meteo.com",
            path: format!("/v1/search?name={}&count=8&language=zh", encode(q)),
            ttl: 86400,
            lookup: Lookup::Search,
        });
    }
    let city = normalized(city).ok_or(Value::Null)?;
    let zone = string(&city["zone"]).parse::<Tz>().unwrap_or(Tz::UTC);
    let today = Utc::now().with_timezone(&zone).date_naive();
    let mut archive = None;
    let lookup = if cmd == "weather-week" {
        Lookup::Week(today)
    } else {
        let s = string(arg);
        let date = NaiveDate::parse_from_str(s, "%Y-%m-%d")
            .ok()
            .filter(|d| d.to_string() == s && s.len() == 10)
            .ok_or(Value::Null)?;
        let offset = (date - today).num_days();
        if offset > 15 {
            return Err(json!({"message":"预报覆盖当地今天起的 16 天。"}));
        }
        if s < "1940-01-01" {
            return Err(json!({"message":"历史天气资料从 1940 年开始。"}));
        }
        if offset < -7 {
            archive = Some(date);
        }
        Lookup::Day(date, offset)
    };
    let params=format!("latitude={}&longitude={}&timezone={}&daily=weather_code,temperature_2m_min,temperature_2m_max",city["lat"],city["lon"],encode(zone.name()));
    if let Some(d) = archive {
        Ok(Request {
            host: "archive-api.open-meteo.com",
            path: format!("/v1/archive?{params}&start_date={d}&end_date={d}"),
            ttl: 86400,
            lookup,
        })
    } else {
        Ok(Request {
            host: "api.open-meteo.com",
            path: format!("/v1/forecast?{params}&past_days=7&forecast_days=16&current=temperature_2m,apparent_temperature,weather_code,is_day&hourly=temperature_2m,weather_code,is_day&forecast_hours=7"),
            ttl: 900,
            lookup,
        })
    }
}
impl App {
    // Exercise the real calendar request, cache and renderer without a network
    // dependency or changes to the desktop profile.
    #[cfg(feature = "verification")]
    pub(super) fn seed_weather_check(&mut self) -> Result<()> {
        let city =
            json!({"name":"杭州","region":"浙江","zone":"Asia/Shanghai","lat":30.27,"lon":120.16});
        self.store.set(|c| c.prefs["weatherCity"] = city.clone())?;
        let search =
            build("weather-search", &json!("杭州"), &city).map_err(|_| "invalid test query")?;
        let cities:Vec<_>=(0..8).map(|i|json!({"name":"杭州","admin1":format!("候选 {}",i+1),"country":"中国","latitude":30.27,"longitude":120.16,"timezone":"Asia/Shanghai"})).collect();
        self.weather
            .cache
            .insert(search.path, (delayed(60000), json!({"results":cities})));
        let q = build("weather-week", &Value::Null, &city).map_err(|_| "invalid test city")?;
        let Lookup::Week(start) = q.lookup else {
            return Err("invalid week".into());
        };
        let dates: Vec<_> = (0..7).map(|i| (start + Days::new(i)).to_string()).collect();
        let (hour, code, light) = if crate::switch("--weather-night") {
            (20, [0, 1, 0, 2, 2, 0], [0, 0, 0, 0, 0, 0])
        } else if crate::switch("--weather-rain") {
            (8, [61, 63, 61, 3, 2, 3], [1, 1, 1, 1, 1, 1])
        } else {
            (15, [0, 2, 2, 3, 2, 1], [1, 1, 0, 0, 0, 0])
        };
        let clock: Vec<_> = (0..6)
            .map(|i| {
                (start.and_hms_opt(hour, 0, 0).unwrap() + chrono::Duration::hours(i))
                    .format("%Y-%m-%dT%H:%M")
                    .to_string()
            })
            .collect();
        self.weather.cache.insert(
            q.path,
            (
                delayed(60000),
                json!({
                    "current":{"time":clock[0],"temperature_2m":5,"weather_code":code[0],"apparent_temperature":3,"is_day":light[0]},
                    "hourly":{"time":clock,"temperature_2m":[5,4,3,1,0,-1],"weather_code":code,"is_day":light},
                    "daily":{
                    "time":dates,"temperature_2m_min":[-6.3,-2.3,2.6,5.7,0.2,-3.4,-4.9],
                    "temperature_2m_max":[5.5,10.6,12.7,10.1,9.9,3.8,6.8],
                    "weather_code":[2,0,3,61,96,71,45]
                }}),
            ),
        );
        Ok(())
    }
    pub(super) fn weather(&mut self, req: Reply, cmd: &str, arg: &Value) {
        if cmd == "weather-source" {
            self.external("https://open-meteo.com/", 0);
            self.reply(req, true);
            return;
        }
        if cmd == "weather-city" {
            let ok = normalized(arg).is_some_and(|city| {
                if self.store.prefs["weatherCity"] == city {
                    return true;
                }
                self.save(|c| c.prefs["weatherCity"] = city)
            });
            if ok {
                self.mark_all();
            }
            self.reply(req, ok);
            return;
        }
        let Request {
            host,
            path,
            ttl,
            lookup,
        } = match build(cmd, arg, &self.store.prefs["weatherCity"]) {
            Ok(r) => r,
            Err(data) => {
                self.reply(req, data);
                return;
            }
        };
        if let Some((_, data)) = self
            .weather
            .cache
            .get(&path)
            .filter(|(until, _)| *until > Instant::now())
        {
            self.reply(req, render(lookup, data));
            return;
        }
        if let Some(queue) = self.weather.pending.get_mut(&path) {
            queue.push((req, lookup));
            return;
        }
        if self.paths.test || self.weather.pending.len() >= 8 {
            self.reply(req, Value::Null);
            return;
        }
        self.weather
            .pending
            .insert(path.clone(), vec![(req, lookup)]);
        let url = path.clone();
        self.worker(
            move || http::json(host, &url).ok(),
            move |app, data| {
                for (r, q) in app.weather.pending.remove(&path).unwrap_or_default() {
                    app.reply(r, data.as_ref().map(|v| render(q, v)).unwrap_or_default());
                }
                if let Some(data) = data {
                    let cache = &mut app.weather.cache;
                    cache.retain(|_, (until, _)| *until > Instant::now());
                    if cache.len() >= 80 {
                        if let Some(key) = cache
                            .iter()
                            .min_by_key(|(_, v)| v.0)
                            .map(|(k, _)| k.clone())
                        {
                            cache.remove(&key);
                        }
                    }
                    cache.insert(path, (delayed(ttl * 1000), data));
                }
            },
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "live Open-Meteo public city lookup and forecast"]
    fn live_forecast() {
        let search = build("weather-search", &json!("上海"), &Value::Null).unwrap();
        let cities = render(
            search.lookup,
            &http::json(search.host, &search.path).unwrap(),
        );
        let city = &cities[0];
        assert!(city["lat"].is_number() && city["lon"].is_number());
        let week = build("weather-week", &Value::Null, city).unwrap();
        let response = http::json(week.host, &week.path).unwrap();
        let days = render(week.lookup, &response);
        assert_eq!(days.as_array().unwrap().len(), 7);
        assert!(days[0]["current"]["temperature_2m"].is_number());
        assert_eq!(days[0]["hours"].as_array().unwrap().len(), 5);
        assert!(days
            .as_array()
            .unwrap()
            .iter()
            .all(|d| d["weather"]["max"].is_number()));
    }
    #[test]
    fn forecast_keeps_city_time_across_midnight_and_limits_hours() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let response = json!({
            "daily":{"time":["2026-12-31"],"temperature_2m_min":[-8],"temperature_2m_max":[-2],"weather_code":[71]},
            "current":{"time":"2026-12-31T23:45","temperature_2m":-6,"weather_code":71,"is_day":0},
            "hourly":{"time":["2026-12-31T23:00","2027-01-01T00:00","2027-01-01T01:00","bad","2027-01-01T02:00","2027-01-01T03:00","2027-01-01T04:00","2027-01-01T05:00"],
              "temperature_2m":[-6,-7,-8,0,-9,-9,-8,-8],"weather_code":[71,75,73],"is_day":[0,0,0]}
        });
        let days = week(date, &response);
        assert_eq!(days[1]["date"], "2027-01-01");
        let hours = days[0]["hours"].as_array().unwrap();
        assert_eq!(hours.len(), 5);
        assert_eq!(hours[0]["time"], "00:00");
        assert_eq!(hours[0]["is_day"], 0);
        assert_eq!(hours[0]["weather_code"], 75);
        assert_eq!(hours[4]["time"], "04:00");
        assert!(hours[4]["weather_code"].is_null());
        assert!(week(date, &json!({})).is_null());
        let city = json!({"name":"杭州","zone":"Asia/Shanghai","lat":30.27,"lon":120.16});
        let local = Utc::now()
            .with_timezone(&chrono_tz::Asia::Shanghai)
            .date_naive();
        let day = build("weather-day", &json!(local.to_string()), &city).unwrap();
        assert_eq!(
            day.path,
            build("weather-week", &Value::Null, &city).unwrap().path
        );
    }
    #[test]
    fn selected_day_and_week_use_the_same_weather_code() {
        let start = NaiveDate::from_ymd_opt(2026, 12, 21).unwrap();
        let data = json!({"daily":{"time":["2026-12-21","2026-12-22"],"temperature_2m_min":[-6.3,-2.3],"temperature_2m_max":[5.5,10.6],"weather_code":[2,0]}});
        let week = render(Lookup::Week(start), &data);
        assert_eq!(week[0]["weather"]["code"], 2);
        assert_eq!(week[1]["weather"]["code"], 0);
        assert_eq!(render(Lookup::Day(start, 0), &data)["code"], 2);
    }
    #[test]
    fn validates_city_calendar_and_history() {
        let c = json!({"lat":31.2,"lon":121.4,"zone":"Asia/Shanghai","name":"上海"});
        assert!(build("weather-day", &json!("2022-02-29"), &c).is_err());
        assert!(build("weather-day", &json!("2020-02-29"), &c)
            .unwrap()
            .host
            .starts_with("archive-"));
        assert!(build("weather-day", &json!("1939-12-31"), &c).is_err());
        let day = NaiveDate::from_ymd_opt(2020, 2, 29).unwrap();
        let v = render(
            Lookup::Week(day),
            &json!({"daily":{"time":["2020-02-29"],"temperature_2m_min":[3],"temperature_2m_max":[12]}}),
        );
        assert_eq!(v[0]["weather"]["max"], 12);
        assert_eq!(v[1]["date"], "2020-03-01");
        assert_eq!(v.as_array().unwrap().len(), 7);
        assert!(build("weather-search", &json!("A&more=x"), &c)
            .unwrap()
            .path
            .contains("A%26more%3Dx"));
    }
}
