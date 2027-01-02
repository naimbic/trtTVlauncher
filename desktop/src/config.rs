//! Saved choices (the TV app kept them in localStorage).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub city: usize,
    pub reciter: usize,
    /// "surah:aya"
    pub quran_pos: String,
    /// The last places listened to (surah, aya), newest first, at most 5 (index.html quranMarks).
    pub quran_marks: Vec<(usize, usize)>,
    pub events_open: bool,
    pub fullscreen: bool,
    pub weather: Option<(String, i64, bool)>,
    /// ms since 1970; the rest screen shows until then.
    pub rest_until: i64,
    /// Show today's aya or dua when the app starts.
    pub intro: bool,
    /// Start reading the Quran after this many idle minutes (0 = never).
    pub idle_minutes: u32,
    /// Play the adhan in the app at prayer times.
    pub adhan_here: bool,
    /// The little friend who tries to play the Quran while it is off.
    pub buddy: bool,
    /// Your mosque's Jumu'ah time ("13:30"); empty = the Dhuhr time.
    pub jumuah_time: String,
    /// The phone remote's API (server.py on the person's server) and its key.
    pub relay_url: String,
    pub relay_token: String,
    pub relay_enabled: bool,
    // LG TV
    pub tv_ip: String,
    pub tv_mac: String,
    pub tv_adhan: bool,
    pub tv_open_home: bool,
    pub tv_play_limit: bool,
    pub play_minutes: u32,
    pub rest_minutes: u32,
    pub adhan_seconds: u32,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            city: 0,
            reciter: 0,
            quran_pos: "1:0".into(),
            quran_marks: Vec::new(),
            events_open: false,
            fullscreen: false,
            weather: None,
            rest_until: 0,
            intro: true,
            idle_minutes: 15,
            adhan_here: true,
            buddy: true,
            jumuah_time: String::new(),
            relay_url: String::new(),
            relay_token: String::new(),
            relay_enabled: false,
            tv_ip: String::new(),
            tv_mac: String::new(),
            tv_adhan: false,
            tv_open_home: false,
            tv_play_limit: false,
            play_minutes: 60,
            rest_minutes: 30,
            adhan_seconds: 210,
        }
    }
}

/// Screenshot checks run with this set, so they never change the person's saved choices.
pub static READ_ONLY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn config_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("TRT Home")
}

pub fn cache_dir() -> PathBuf {
    dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join("TRT Home")
}

/// The files the `tv` script uses, so a TV already paired with it works here too.
pub fn lgtv_dir() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")).join(".config")
}

impl Config {
    fn path() -> PathBuf {
        config_dir().join("settings.json")
    }

    pub fn load() -> Config {
        let mut c: Config = std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        if c.tv_ip.is_empty() {
            // Reuse the address saved for the `tv` script.
            if let Ok(t) = std::fs::read_to_string(lgtv_dir().join("lgtv-settings.json")) {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&t) {
                    c.tv_ip = v.get("ip").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    c.tv_mac = v.get("mac").and_then(|x| x.as_str()).unwrap_or("").to_string();
                }
            }
        }
        if c.city >= crate::prayer::CITIES.len() {
            c.city = 0;
        }
        c
    }

    pub fn save(&self) {
        if READ_ONLY.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let _ = std::fs::create_dir_all(config_dir());
        if let Ok(t) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(Self::path(), t);
        }
    }

    pub fn position(&self) -> (usize, usize) {
        let mut it = self.quran_pos.split(':');
        let s = it.next().and_then(|x| x.parse().ok()).filter(|n| (1..=114).contains(n)).unwrap_or(1);
        let a = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
        (s, a)
    }
}
