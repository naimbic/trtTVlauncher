//! Prayer times, Hijri date and Islamic event countdowns, following the TV app's own rules
//! (see MECHANICS.md for where each number comes from).

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, TimeZone, Utc};

/// name, latitude, longitude (index.html, CITIES)
pub const CITIES: [(&str, f64, f64); 7] = [
    ("Agadir", 30.43, -9.60),
    ("Casablanca", 33.57, -7.59),
    ("Rabat", 34.02, -6.83),
    ("Marrakesh", 31.63, -7.99),
    ("Fez", 34.03, -5.00),
    ("Tangier", 35.77, -5.80),
    ("Oujda", 34.68, -1.91),
];

pub const NAMES: [&str; 5] = ["Fajr", "Dhuhr", "Asr", "Maghrib", "Isha"];
pub const AR_NAMES: [&str; 5] = ["الفجر", "الظهر", "العصر", "المغرب", "العشاء"];

pub const FAJR_ANGLE: f64 = 19.0;
pub const ISHA_ANGLE: f64 = 17.0;
pub const SUNSET_ALT: f64 = -0.833;
pub const DHUHR_PLUS_MIN: f64 = 5.0;
pub const MAGHRIB_PLUS_MIN: f64 = 5.0;

/// habous.gov.ma city codes, in the order of CITIES (index.html CITIES[3]).
pub const HABOUS_CODES: [u32; 7] = [117, 58, 1, 104, 81, 14, 31];

type Official = std::collections::BTreeMap<String, std::collections::HashMap<String, Vec<Vec<String>>>>;
static OFFICIAL: std::sync::RwLock<Option<Official>> = std::sync::RwLock::new(None);
static JUMUAH_TIME: std::sync::RwLock<String> = std::sync::RwLock::new(String::new());

fn official_file() -> std::path::PathBuf {
    crate::config::cache_dir().join("habous.json")
}

/// Your mosque's Jumu'ah time ("13:30"); empty = the Dhuhr time (index.html JUMUAH_TIME).
pub fn set_jumuah(t: &str) {
    *JUMUAH_TIME.write().unwrap() = t.trim().to_string();
}

/// The official times saved earlier.
pub fn load_official() {
    let saved: Official = std::fs::read_to_string(official_file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    *OFFICIAL.write().unwrap() = Some(saved);
}

fn fetch_month(year: i32, month: u32) -> Result<std::collections::HashMap<String, Vec<Vec<String>>>, String> {
    let url = format!("https://www.habous.gov.ma/data/horaires-{year}-{month:02}.js");
    let text = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent("tv-home-prayer-times/1.0")
        .build()
        .get(&url)
        .call()
        .map_err(|e| e.to_string())?
        .into_string()
        .map_err(|e| e.to_string())?;
    // Read as data only: it is never run.
    let start = text.find("push(").ok_or("no data")? + 5;
    let end = text.rfind(')').ok_or("no data")?;
    let data: serde_json::Value = serde_json::from_str(&text[start..end]).map_err(|e| e.to_string())?;
    if data["annee"].as_i64() != Some(year as i64) || data["mois"].as_u64() != Some(month as u64) {
        return Err("another month".into());
    }
    let good = |t: &str| t.len() == 5 && t.as_bytes()[2] == b':' && t.chars().enumerate().all(|(i, c)| i == 2 || c.is_ascii_digit());
    let mut rows = std::collections::HashMap::new();
    for v in data["villes"].as_array().ok_or("no cities")? {
        let Some(code) = v["c"].as_u64() else { continue };
        if !HABOUS_CODES.contains(&(code as u32)) {
            continue;
        }
        let days: Vec<Vec<String>> = v["h"]
            .as_array()
            .map(|h| h.iter().map(|r| r.as_array().map(|r| r.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()).collect())
            .unwrap_or_default();
        if days.iter().all(|r: &Vec<String>| r.len() == 6 && r.iter().all(|t| good(t))) {
            rows.insert(code.to_string(), days);
        }
    }
    if rows.len() != HABOUS_CODES.len() {
        return Err("incomplete".into());
    }
    Ok(rows)
}

/// Fetches this month and next from habous.gov.ma (in the background) and keeps the last three.
pub fn refresh_official() {
    std::thread::spawn(|| {
        let today = Local::now().date_naive();
        for step in 0..2u32 {
            let m0 = today.month0() + step;
            let (year, month) = (today.year() + (m0 / 12) as i32, m0 % 12 + 1);
            if let Ok(rows) = fetch_month(year, month) {
                let mut guard = OFFICIAL.write().unwrap();
                let map = guard.get_or_insert_with(Default::default);
                map.insert(format!("{year}-{month:02}"), rows);
                while map.len() > 3 {
                    let first = map.keys().next().cloned().unwrap();
                    map.remove(&first);
                }
                let _ = std::fs::create_dir_all(crate::config::cache_dir());
                if let Ok(t) = serde_json::to_string(&*map) {
                    let _ = std::fs::write(official_file(), t);
                }
            }
        }
    });
}

fn hm(t: &str) -> Option<(u32, u32)> {
    let (h, m) = t.split_once(':')?;
    Some((h.parse().ok()?, m.parse().ok()?))
}

fn at_local(day: NaiveDate, (h, m): (u32, u32)) -> DateTime<Local> {
    let naive = day.and_hms_opt(h.min(23), m.min(59), 0).unwrap();
    Local.from_local_datetime(&naive).earliest().unwrap_or_else(|| Local.from_utc_datetime(&naive))
}

/// True on Fridays: the noon prayer is Jumu'ah.
pub fn is_friday(day: NaiveDate) -> bool {
    day.weekday() == chrono::Weekday::Fri
}

pub fn name(i: usize, day: NaiveDate) -> &'static str {
    if i == 1 && is_friday(day) { "Jumu’ah" } else { NAMES[i] }
}

pub fn ar_name(i: usize, day: NaiveDate) -> &'static str {
    if i == 1 && is_friday(day) { "الجمعة" } else { AR_NAMES[i] }
}

/// The five prayer times of a local calendar day at a place, as local times: the Ministry of
/// Habous's official table when it has the day, else calculated (index.html prayerTimes).
pub fn prayer_times(day: NaiveDate, lat: f64, lng: f64) -> [DateTime<Local>; 5] {
    let jumuah = if is_friday(day) { hm(&JUMUAH_TIME.read().unwrap()) } else { None };
    if let Some(idx) = CITIES.iter().position(|c| c.1 == lat && c.2 == lng) {
        let key = format!("{}-{:02}", day.year(), day.month());
        let row = OFFICIAL
            .read()
            .unwrap()
            .as_ref()
            .and_then(|m| m.get(&key))
            .and_then(|c| c.get(&HABOUS_CODES[idx].to_string()))
            .and_then(|days| days.get(day.day0() as usize).cloned());
        if let Some(row) = row {
            let t: Vec<Option<(u32, u32)>> = row.iter().map(|x| hm(x)).collect();
            if t.iter().all(|x| x.is_some()) {
                let t: Vec<(u32, u32)> = t.into_iter().flatten().collect();
                // columns: Fajr, Chorouq (sunrise), Dhuhr, Asr, Maghrib, Isha
                return [
                    at_local(day, t[0]),
                    at_local(day, jumuah.unwrap_or(t[2])),
                    at_local(day, t[3]),
                    at_local(day, t[4]),
                    at_local(day, t[5]),
                ];
            }
        }
    }
    let mut calc = calculated_times(day, lat, lng);
    if let Some(j) = jumuah {
        calc[1] = at_local(day, j);
    }
    calc
}

/// The time of the next Jumu'ah (this Friday if it hasn't passed yet).
pub fn next_jumuah(now: DateTime<Local>, lat: f64, lng: f64) -> DateTime<Local> {
    let today = now.date_naive();
    let ahead = (12 - today.weekday().num_days_from_sunday() as i64) % 7;
    let mut friday = today + Duration::days(ahead);
    if friday == today && prayer_times(friday, lat, lng)[1] < now {
        friday += Duration::days(7);
    }
    prayer_times(friday, lat, lng)[1]
}

/// The sun-position calculation (Moroccan angles), used for days the Ministry hasn't published.
pub fn calculated_times(day: NaiveDate, lat: f64, lng: f64) -> [DateTime<Local>; 5] {
    let rad = std::f64::consts::PI / 180.0;
    // Days since 2000-01-01 12:00 UTC, at noon UTC of this date.
    let noon_utc = Utc.with_ymd_and_hms(day.year(), day.month(), day.day(), 12, 0, 0).unwrap();
    let d = noon_utc.timestamp() as f64 / 86400.0 - 10957.5;
    let g = (357.529 + 0.98560028 * d) * rad;
    let q = 280.459 + 0.98564736 * d;
    let l = (q + 1.915 * g.sin() + 0.02 * (2.0 * g).sin()) * rad;
    let e = (23.439 - 0.00000036 * d) * rad;
    let decl = (e.sin() * l.sin()).asin();
    let ra = (e.cos() * l.sin()).atan2(l.cos()) / rad / 15.0;
    let eqt = ((q / 15.0 - ra) % 24.0 + 36.0) % 24.0 - 12.0;
    let noon = 12.0 - eqt - lng / 15.0;
    let hours = |alt: f64| -> f64 {
        let c = ((alt * rad).sin() - (lat * rad).sin() * decl.sin()) / ((lat * rad).cos() * decl.cos());
        c.clamp(-1.0, 1.0).acos() / rad / 15.0
    };
    let asr_alt = (1.0 / (1.0 + (lat * rad - decl).abs().tan())).atan() / rad;
    let h = [
        noon - hours(-FAJR_ANGLE),
        noon + DHUHR_PLUS_MIN / 60.0,
        noon + hours(asr_alt),
        noon + hours(SUNSET_ALT) + MAGHRIB_PLUS_MIN / 60.0,
        noon + hours(-ISHA_ANGLE),
    ];
    let start = Utc.with_ymd_and_hms(day.year(), day.month(), day.day(), 0, 0, 0).unwrap();
    h.map(|hh| (start + Duration::minutes(js_round(hh * 60.0))).with_timezone(&Local))
}

/// JavaScript's Math.round: halves go up (towards +infinity).
pub fn js_round(x: f64) -> i64 {
    (x + 0.5).floor() as i64
}

/// Index of the next prayer today and when it is (tomorrow's Fajr after Isha).
pub fn next_prayer(now: DateTime<Local>, lat: f64, lng: f64) -> (usize, DateTime<Local>, [DateTime<Local>; 5]) {
    let times = prayer_times(now.date_naive(), lat, lng);
    for (i, t) in times.iter().enumerate() {
        if *t > now {
            return (i, *t, times);
        }
    }
    let tomorrow = prayer_times(now.date_naive() + Duration::days(1), lat, lng);
    (0, tomorrow[0], times)
}

pub const MONTHS: [&str; 12] = [
    "محرم", "صفر", "ربيع الأول", "ربيع الآخر", "جمادى الأولى", "جمادى الآخرة", "رجب", "شعبان", "رمضان", "شوال",
    "ذو القعدة", "ذو الحجة",
];

/// hijri month, day, Arabic name, English name (index.html, EVENTS)
pub const EVENTS: [(u32, i64, &str, &str); 9] = [
    (1, 1, "رأس السنة الهجرية", "Islamic New Year"),
    (1, 10, "عاشوراء", "Ashura"),
    (3, 12, "المولد النبوي", "Mawlid"),
    (7, 27, "الإسراء والمعراج", "Isra and Miraj"),
    (9, 1, "رمضان", "Ramadan"),
    (9, 27, "ليلة القدر", "Laylat al-Qadr"),
    (10, 1, "عيد الفطر", "Eid al-Fitr"),
    (12, 9, "يوم عرفة", "Day of Arafah"),
    (12, 10, "عيد الأضحى", "Eid al-Adha"),
];

#[derive(Clone, Debug)]
pub struct Coming {
    pub left: i64,
    pub ar: String,
    pub en: String,
}

#[derive(Clone, Debug, Default)]
pub struct HijriInfo {
    /// "١٢ رجب ١٤٤٨ هـ"
    pub line: String,
    /// The big number on the events card and the crescent badge.
    pub main_left: Option<i64>,
    pub main_label: String,
    pub main_ar: String,
    /// Up to three other events.
    pub next: Vec<Coming>,
    pub has_main: bool,
}

pub fn arabic_digits(n: i64) -> String {
    n.to_string()
        .chars()
        .map(|c| if let Some(d) = c.to_digit(10) { char::from_u32(0x0660 + d).unwrap() } else { c })
        .collect()
}

/// Hijri date and events from the month table in hijri.js ([year, month, first day]).
pub fn hijri(table: &[(i64, u32, NaiveDate)], today: NaiveDate) -> HijriInfo {
    let mut info = HijriInfo::default();
    if table.is_empty() {
        return info;
    }
    let mut i = 0;
    while i + 1 < table.len() && table[i + 1].2 <= today {
        i += 1;
    }
    let (year, month, start) = table[i];
    let day = (today - start).num_days() + 1;
    info.line = format!("{} {} {} هـ", arabic_digits(day), MONTHS[(month as usize - 1).min(11)], arabic_digits(year));
    let mut coming: Vec<Coming> = Vec::new();
    for m in table {
        for e in EVENTS.iter() {
            let left = (m.2 - today).num_days() + e.1 - 1;
            if m.1 == e.0 && left >= 0 {
                coming.push(Coming { left, ar: e.2.into(), en: e.3.into() });
            }
        }
    }
    coming.sort_by_key(|c| c.left);
    let ramadan = coming.iter().find(|c| c.en == "Ramadan").cloned();
    let (main_left, label, ar) = if month == 9 {
        (Some(day), "Ramadan, day".to_string(), "رمضان".to_string())
    } else if let Some(r) = ramadan {
        let label = if r.left == 0 {
            "Ramadan Mubarak".to_string()
        } else if r.left == 1 {
            "day to Ramadan".to_string()
        } else {
            "days to Ramadan".to_string()
        };
        (Some(r.left), label, r.ar.clone())
    } else {
        (None, String::new(), String::new())
    };
    info.has_main = main_left.is_some();
    info.main_left = main_left;
    info.main_label = label;
    info.main_ar = ar;
    info.next = coming.into_iter().filter(|c| c.en != "Ramadan").take(3).collect();
    info
}

/// Position on the north-pole map of the adhan screen (radius 1000 = South Pole,
/// longitude 9.6 W at the top).
pub fn on_map(lat: f64, lon: f64) -> (f64, f64) {
    let r = (90.0 - lat) / 180.0 * 1000.0;
    let a = (lon + 9.6) * std::f64::consts::PI / 180.0;
    (-r * a.sin(), -r * a.cos())
}

/// SVG path of the night side, the sun's map position, for this moment.
pub fn night_and_sun(now: DateTime<Local>) -> (String, (f64, f64)) {
    let rad = std::f64::consts::PI / 180.0;
    let day = now.ordinal() as f64;
    let mut dec = 23.44 * (2.0 * std::f64::consts::PI * (284.0 + day) / 365.0).sin();
    if dec.abs() < 0.2 {
        dec = if dec < 0.0 { -0.2 } else { 0.2 };
    }
    let u = now.with_timezone(&Utc);
    let sun_lon = -15.0 * (u.hour_f() - 12.0);
    let mut edge = Vec::new();
    let mut lon = 0.0;
    while lon < 360.0 {
        let lat = (-((lon - sun_lon) * rad).cos() / (dec * rad).tan()).atan() / rad;
        let (x, y) = on_map(lat, lon);
        edge.push(format!("{x:.1},{y:.1}"));
        lon += 3.0;
    }
    let mut d = format!("M{}Z", edge.join("L"));
    if dec > 0.0 {
        d.push_str("M-1000,0a1000,1000 0 1,0 2000,0a1000,1000 0 1,0 -2000,0Z");
    }
    (d, on_map(dec, sun_lon))
}

trait HourF {
    fn hour_f(&self) -> f64;
}
impl HourF for DateTime<Utc> {
    fn hour_f(&self) -> f64 {
        use chrono::Timelike;
        self.hour() as f64 + self.minute() as f64 / 60.0
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn prints_today_for_agadir() {
        use chrono::Timelike;
        let times = super::prayer_times(chrono::Local::now().date_naive(), 30.43, -9.60);
        for (n, t) in super::NAMES.iter().zip(times) {
            println!("{n:8} {:02}:{:02}", t.hour(), t.minute());
        }
    }
}

#[cfg(test)]
mod official_tests {
    #[test]
    fn habous_month_is_read_and_used() {
        use chrono::{Datelike, Timelike};
        let day = chrono::Local::now().date_naive();
        let rows = super::fetch_month(day.year(), day.month()).expect("habous.gov.ma answers");
        let agadir = &rows["117"][day.day0() as usize];
        println!("official Agadir today: {agadir:?}");
        let mut map = super::Official::new();
        map.insert(format!("{}-{:02}", day.year(), day.month()), rows.clone());
        *super::OFFICIAL.write().unwrap() = Some(map);
        let t = super::prayer_times(day, 30.43, -9.60);
        let shown: Vec<String> = t.iter().map(|x| format!("{:02}:{:02}", x.hour(), x.minute())).collect();
        println!("app now shows:        {shown:?}");
        assert_eq!(shown[0], agadir[0]);
        assert_eq!(shown[1], agadir[2]);
        assert_eq!(shown[4], agadir[5]);
        println!("calculated:           {:?}", super::calculated_times(day, 30.43, -9.60).iter().map(|x| format!("{:02}:{:02}", x.hour(), x.minute())).collect::<Vec<_>>());
    }
}
