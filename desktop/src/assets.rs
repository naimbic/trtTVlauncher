//! Finding and reading the app's own files: photos, Quran text and timings, daily ayat and duas,
//! the Hijri month table, fonts and the adhan recording.

use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The folder holding the app's files: beside the program, in a macOS bundle's Resources,
/// or the project's assets folder while developing.
pub fn asset_dir() -> PathBuf {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("assets"));
            candidates.push(dir.join("../Resources/assets"));
            candidates.push(dir.join("../../assets"));
            candidates.push(dir.join("../../../assets"));
        }
    }
    candidates.push(PathBuf::from("assets"));
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets"));
    for c in &candidates {
        if c.join("fonts").is_dir() {
            return c.clone();
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets")
}

/// Reads `window.NAME = {...};` / `var NAME = [...];` files as JSON.
fn read_js_json(path: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(path).ok()?;
    let start = text.find('=')? + 1;
    let body = text[start..].trim().trim_end_matches(';').trim();
    serde_json::from_str(body).ok()
}

#[derive(Clone, Debug, Deserialize)]
pub struct Mosque {
    pub name: String,
    pub place: String,
    pub url: String,
    #[serde(default)]
    pub video: Option<String>,
    pub by: String,
    pub license: String,
}

pub fn mosques(dir: &Path) -> Vec<Mosque> {
    read_js_json(&dir.join("mosques.js"))
        .and_then(|v| serde_json::from_value::<Vec<Mosque>>(v).ok())
        .unwrap_or_default()
}

#[derive(Clone, Debug, Deserialize)]
pub struct DailyItem {
    #[serde(rename = "ref")]
    pub reference: String,
    pub surah: String,
    pub name: String,
    pub ar: String,
    pub en: String,
}

#[derive(Clone, Debug, Deserialize, Default)]
pub struct Daily {
    pub aya: Vec<DailyItem>,
    pub dua: Vec<DailyItem>,
}

pub fn daily(dir: &Path) -> Daily {
    read_js_json(&dir.join("daily.js")).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}

/// Surah names for the list: (Arabic, English, number of ayat), from surahs.js.
pub fn surah_names(dir: &Path) -> Vec<(String, String, usize)> {
    match read_js_json(&dir.join("surahs.js")) {
        Some(Value::Array(rows)) => rows
            .iter()
            .filter_map(|r| Some((r.get(0)?.as_str()?.to_string(), r.get(1)?.as_str()?.to_string(), r.get(2)?.as_u64()? as usize)))
            .collect(),
        _ => Vec::new(),
    }
}

pub fn hijri_table(dir: &Path) -> Vec<(i64, u32, NaiveDate)> {
    let mut out = Vec::new();
    if let Some(Value::Array(rows)) = read_js_json(&dir.join("hijri.js")) {
        for r in rows {
            let (Some(y), Some(m), Some(d)) = (r.get(0).and_then(|v| v.as_i64()), r.get(1).and_then(|v| v.as_u64()), r.get(2).and_then(|v| v.as_str())) else { continue };
            if let Ok(date) = NaiveDate::parse_from_str(d, "%Y-%m-%d") {
                out.push((y, m as u32, date));
            }
        }
    }
    out
}

/// One aya's timing: start and end in ms, and optionally (word number from 1, start ms).
#[derive(Clone, Debug, Default)]
pub struct AyaTime {
    pub from: f64,
    pub to: f64,
    pub words: Vec<(usize, f64)>,
}

#[derive(Clone, Debug)]
pub struct Recording {
    pub file: String,
    pub times: Vec<AyaTime>,
    pub backup: Option<Box<Recording>>,
}

#[derive(Clone, Debug)]
pub struct Surah {
    pub number: usize,
    pub name: String,
    pub english: String,
    pub verses: Vec<Vec<String>>,
    /// Keyed by the reciter's English name.
    pub audio: Vec<(String, Recording)>,
}

fn recording(v: &Value) -> Option<Recording> {
    let file = v.get("file")?.as_str()?.to_string();
    let times = v
        .get("times")?
        .as_array()?
        .iter()
        .map(|t| AyaTime {
            from: t.get("from").and_then(|x| x.as_f64()).unwrap_or(0.0),
            to: t.get("to").and_then(|x| x.as_f64()).unwrap_or(0.0),
            words: t
                .get("words")
                .and_then(|w| w.as_array())
                .map(|ws| {
                    ws.iter()
                        .filter_map(|w| Some((w.get(0)?.as_u64()? as usize, w.get(1)?.as_f64()?)))
                        .collect()
                })
                .unwrap_or_default(),
        })
        .collect();
    let backup = v.get("backup").and_then(recording).map(Box::new);
    Some(Recording { file, times, backup })
}

pub fn surah(dir: &Path, number: usize) -> Option<Surah> {
    let v = read_js_json(&dir.join("quran").join(format!("{number}.js")))?;
    let verses = v
        .get("verses")?
        .as_array()?
        .iter()
        .map(|a| a.as_array().map(|ws| ws.iter().filter_map(|w| w.as_str().map(String::from)).collect()).unwrap_or_default())
        .collect();
    let mut audio = Vec::new();
    if let Some(Value::Object(map)) = v.get("audio") {
        for (k, a) in map {
            if let Some(r) = recording(a) {
                audio.push((k.clone(), r));
            }
        }
    }
    Some(Surah {
        number,
        name: v.get("name")?.as_str()?.to_string(),
        english: v.get("english")?.as_str()?.to_string(),
        verses,
        audio,
    })
}

/// Reads an image file and scales it so its larger side is at most `max`.
pub fn load_image(path: &Path, max: u32) -> Option<egui::ColorImage> {
    let img = image::open(path).ok()?;
    let img = if img.width() > max || img.height() > max { img.resize(max, max, image::imageops::FilterType::Triangle) } else { img };
    let rgba = img.to_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()))
}
