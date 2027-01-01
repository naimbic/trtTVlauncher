//! Quran read-along: one audio file per surah, the aya on screen follows the recitation and the
//! recited word is highlighted (word times from quran.com, or estimated from aya times).

use crate::app::App;
use crate::assets::{self, AyaTime, Surah};
use crate::audio::{Event, Player};
use crate::config::Config;
use std::sync::mpsc::{channel, Receiver, Sender};

pub struct Reciter {
    pub ar: &'static str,
    pub en: &'static str,
    pub pic: Option<&'static str>,
    pub by: &'static str,
}

/// index.html, RECITERS
pub const RECITERS: [Reciter; 5] = [
    Reciter { ar: "مشاري العفاسي", en: "Mishary Alafasy", pic: Some("faces/alafasy.jpg"), by: "M. R. Alafasy · CC BY-SA 4.0" },
    Reciter { ar: "عبدالرحمن السديس", en: "Al-Sudais", pic: Some("faces/sudais.jpg"), by: "Prime Minister's Office, India · GODL" },
    Reciter { ar: "حسن صالح", en: "Hassan Saleh", pic: None, by: "" },
    Reciter { ar: "علي جابر", en: "Ali Jaber", pic: Some("faces/alijaber.png"), by: "Engalali9 · CC0" },
    Reciter { ar: "محمود خليل الحصري", en: "Al-Husary", pic: Some("faces/husary.jpg"), by: "Zubairkhan1 · public domain" },
];

/// The highlight takes a moment to arrive, so it runs this far ahead (index.html LEAD).
pub const LEAD_MS: f64 = 80.0;

/// Al-Fatiha and Juz Amma (78-114), Alafasy: saved with the app, they play without internet.
pub fn is_saved(n: usize) -> bool {
    n == 1 || n >= 78
}

pub struct Src {
    pub who: usize,
    pub file: String,
    pub times: Vec<AyaTime>,
}

pub struct Quran {
    pub open: bool,
    pub open_since: f64,
    pub reciter: usize,
    pub surah: Option<Surah>,
    pub sources: Vec<Src>,
    pub source: usize,
    pub who_shown: usize,
    pub aya: usize,
    pub aya_since: f64,
    pub word: i32,
    pub failed: bool,
    pub online: bool,
    pub ready: bool,
    pub load_id: Option<u64>,
    pub player: Player,
    asked: u64,
    pending: Option<(usize, usize, i32, u64)>,
    net_tx: Sender<(u64, bool)>,
    net_rx: Receiver<(u64, bool)>,
    /// Vertical scroll of a long aya, in points, eased.
    pub scroll: f32,
}

impl Quran {
    pub fn new(cfg: &Config) -> Quran {
        let (net_tx, net_rx) = channel();
        Quran {
            open: false,
            open_since: -10.0,
            reciter: if cfg.reciter < RECITERS.len() { cfg.reciter } else { 0 },
            surah: None,
            sources: Vec::new(),
            source: 0,
            who_shown: 0,
            aya: 0,
            aya_since: 0.0,
            word: -1,
            failed: false,
            online: true,
            ready: false,
            load_id: None,
            player: Player::new(),
            asked: 0,
            pending: None,
            net_tx,
            net_rx,
            scroll: 0.0,
        }
    }

    pub fn playing(&self) -> bool {
        self.player.is_playing()
    }

    pub fn loading_percent(&self) -> Option<u32> {
        if self.open && self.player.loading.is_some() {
            Some(self.player.progress.load(std::sync::atomic::Ordering::Relaxed))
        } else {
            None
        }
    }
}

pub fn open(app: &mut App) {
    if app.quran.open {
        return;
    }
    app.quran.open = true;
    app.quran.open_since = app.time;
    let (s, a) = app.cfg.position();
    load_surah(app, s, a, 0);
}

/// One small request first: does anything answer? Offline, only the saved surahs can play.
pub fn load_surah(app: &mut App, number: usize, start: usize, step: i32) {
    let q = &mut app.quran;
    q.asked += 1;
    let mine = q.asked;
    q.player.stop();
    q.ready = false;
    q.load_id = None;
    q.pending = Some((number, start, step, mine));
    let tx = q.net_tx.clone();
    std::thread::spawn(move || {
        let up = match ureq::AgentBuilder::new()
            .timeout(std::time::Duration::from_secs(4))
            .build()
            .get("https://api.open-meteo.com/v1/forecast?latitude=0&longitude=0")
            .call()
        {
            Ok(_) | Err(ureq::Error::Status(_, _)) => true,
            Err(_) => false,
        };
        let _ = tx.send((mine, up));
    });
}

fn open_surah(app: &mut App, number: usize, start: usize) {
    app.cfg.quran_pos = format!("{number}:{start}");
    app.cfg.save();
    let Some(data) = assets::surah(&app.dir, number) else {
        app.toast("Could not open the surah");
        return;
    };
    let sources = sources_for(&data, app.quran.reciter, app.quran.online);
    let start = if start < data.verses.len() { start } else { 0 };
    app.quran.surah = Some(data);
    app.quran.sources = sources;
    if app.quran.sources.is_empty() {
        app.toast("No recitation for this surah");
        return;
    }
    use_source(app, 0, start);
}

/// Where this surah can be heard, best first: the chosen reciter, their second server, then Alafasy.
fn sources_for(data: &Surah, reciter: usize, online: bool) -> Vec<Src> {
    let rec = |n: usize| data.audio.iter().find(|(k, _)| k == RECITERS[n].en).map(|(_, r)| r);
    let mut list = Vec::new();
    let saved = if is_saved(data.number) {
        rec(0).map(|r| Src { who: 0, file: format!("audio/{}.mp3", data.number), times: r.times.clone() })
    } else {
        None
    };
    if let Some(s) = &saved {
        if !online {
            return vec![Src { who: s.who, file: s.file.clone(), times: s.times.clone() }];
        }
    }
    let mut saved = saved;
    if reciter == 0 {
        if let Some(s) = saved.take() {
            list.push(s);
        }
    }
    let order: Vec<usize> = if reciter == 0 { vec![0] } else { vec![reciter, 0] };
    for n in order {
        if n == 0 && reciter != 0 {
            if let Some(s) = saved.take() {
                list.push(s);
            }
        }
        if let Some(a) = rec(n) {
            list.push(Src { who: n, file: a.file.clone(), times: a.times.clone() });
            if let Some(b) = &a.backup {
                list.push(Src { who: n, file: b.file.clone(), times: b.times.clone() });
            }
        }
    }
    list
}

fn use_source(app: &mut App, n: usize, start: usize) {
    app.quran.source = n;
    app.quran.who_shown = app.quran.sources[n].who;
    app.quran.failed = false;
    play_from(app, start);
}

fn next_source(app: &mut App) {
    if app.quran.surah.is_none() || app.quran.failed {
        return;
    }
    if app.quran.source + 1 < app.quran.sources.len() {
        app.toast("Audio server not responding: trying a backup");
        let (n, a) = (app.quran.source + 1, app.quran.aya);
        use_source(app, n, a);
    } else {
        app.quran.failed = true;
        app.quran.player.stop();
        app.toast("No internet: the recitation cannot play");
    }
}

fn show_aya(app: &mut App, i: usize) {
    let q = &mut app.quran;
    q.aya = i;
    q.word = -1;
    q.aya_since = app.time;
    q.scroll = 0.0;
    if let Some(s) = &q.surah {
        let n = s.number;
        app.cfg.quran_pos = format!("{}:{}", n, i);
        if i > 0 {
            set_mark(app, n, Some(i));
        }
        app.cfg.save();
    }
}

/// The last places listened to, newest first, so another surah doesn't lose them (index.html marks).
pub fn marks(app: &App) -> Vec<(usize, usize)> {
    let mut list = app.cfg.quran_marks.clone();
    let at = app.cfg.position();
    if list.is_empty() && at.1 > 0 {
        list.push(at);
    }
    list
}

/// Remember a place; `None` = the surah was finished (index.html setMark).
pub fn set_mark(app: &mut App, number: usize, aya: Option<usize>) {
    let mut list: Vec<(usize, usize)> = marks(app).into_iter().filter(|m| m.0 != number).collect();
    if let Some(i) = aya {
        list.insert(0, (number, i));
    }
    list.truncate(5);
    app.cfg.quran_marks = list;
    app.cfg.save();
}

/// Picked in the surah list.
pub fn choose(app: &mut App, number: usize, aya: usize) {
    app.surah_list = false;
    if app.quran.open {
        load_surah(app, number, aya, 1);
    }
}

fn play_from(app: &mut App, i: usize) {
    show_aya(app, i);
    let src = &app.quran.sources[app.quran.source];
    let start = if i > 0 { src.times.get(i).map(|t| t.from).unwrap_or(0.0) } else { 0.0 };
    let file = src.file.clone();
    let dir = app.dir.clone();
    app.quran.ready = false;
    app.quran.load_id = Some(app.quran.player.load(&file, &dir, start));
}

/// Which word is being recited at time t (ms) in the aya on screen.
pub fn word_at(times: &AyaTime, words: &[String], t: f64) -> i32 {
    if !times.words.is_empty() {
        let mut found = -1;
        for (n, start) in &times.words {
            if *start <= t {
                found = *n as i32 - 1;
            }
        }
        return found;
    }
    let _ = words;
    -1 // this recitation has no word timings: don't guess (index.html wordAt, commit aa4f3a4)
}

pub fn update(app: &mut App) {
    // The internet check for the surah being opened.
    while let Ok((id, up)) = app.quran.net_rx.try_recv() {
        let Some((mut number, mut start, step, mine)) = app.quran.pending else { continue };
        if id != mine || mine != app.quran.asked || !app.quran.open {
            continue;
        }
        app.quran.pending = None;
        app.quran.online = up;
        if !up && !is_saved(number) {
            app.toast("No internet: playing the surahs saved with the app");
            number = if step == -1 || step == 0 { 1 } else { 78 };
            start = 0;
        }
        open_surah(app, number, start);
    }
    match app.quran.player.poll() {
        Some(Event::Started(id)) if Some(id) == app.quran.load_id => {
            app.quran.ready = true;
            prefetch_next(app);
        }
        Some(Event::Failed(id, _)) if Some(id) == app.quran.load_id => next_source(app),
        _ => {}
    }
    if !app.quran.open {
        return;
    }
    if app.quran.ready && app.quran.player.finished() {
        let n = app.quran.surah.as_ref().map(|s| s.number).unwrap_or(1);
        set_mark(app, n, None);
        load_surah(app, n % 114 + 1, 0, 1);
        return;
    }
    follow(app);
}

fn follow(app: &mut App) {
    let q = &app.quran;
    if !q.ready || !q.player.is_playing() {
        return;
    }
    let Some(s) = &q.surah else { return };
    let times = &q.sources[q.source].times;
    if times.is_empty() {
        return;
    }
    let t = q.player.pos_ms() + LEAD_MS;
    let mut i = 0;
    while i + 1 < s.verses.len() && i + 1 < times.len() && times[i + 1].from <= t {
        i += 1;
    }
    if i != q.aya {
        show_aya(app, i);
    }
    let q = &app.quran;
    let s = q.surah.as_ref().unwrap();
    let times = &q.sources[q.source].times;
    let k = times.get(q.aya).map(|tt| word_at(tt, &s.verses[q.aya], t)).unwrap_or(-1);
    app.quran.word = k;
}

/// While a surah plays, download the next one in the background, so the recitation goes on
/// without a pause when this one ends.
fn prefetch_next(app: &App) {
    let Some(current) = &app.quran.surah else { return };
    let next = current.number % 114 + 1;
    let (dir, reciter, online) = (app.dir.clone(), app.quran.reciter, app.quran.online);
    if !online {
        return;
    }
    std::thread::spawn(move || {
        let Some(data) = assets::surah(&dir, next) else { return };
        if let Some(src) = sources_for(&data, reciter, online).into_iter().next() {
            if src.file.starts_with("http") {
                let _ = crate::audio::download(&src.file, &std::sync::atomic::AtomicU32::new(0));
            }
        }
    });
}

pub fn close(app: &mut App) {
    if !app.quran.open {
        return;
    }
    app.surah_list = false;
    let q = &mut app.quran;
    q.open = false;
    q.open_since = app.time;
    q.asked += 1;
    q.pending = None;
    q.ready = false;
    q.load_id = None;
    q.player.stop();
}

/// Closed by the viewer.
pub fn shut(app: &mut App) {
    close(app);
}

/// The big Quran button: open, pause, carry on, or start again.
pub fn button(app: &mut App) {
    if !app.quran.open {
        open(app);
    } else if app.quran.player.is_playing() {
        app.quran.player.pause();
    } else if app.quran.player.has_track() && app.quran.player.is_paused() && !app.quran.failed {
        app.quran.player.resume();
    } else if app.quran.player.loading.is_none() && app.quran.pending.is_none() {
        let (s, a) = app.cfg.position();
        load_surah(app, s, a, 0);
    }
}

pub fn prev(app: &mut App) {
    if app.quran.open {
        let s = app.cfg.position().0;
        load_surah(app, (s + 112) % 114 + 1, 0, -1);
    }
}

pub fn next(app: &mut App) {
    if app.quran.open {
        let s = app.cfg.position().0;
        load_surah(app, s % 114 + 1, 0, 1);
    }
}

/// Next reciter: same aya, new voice.
pub fn next_reciter(app: &mut App) {
    if !app.quran.open {
        return;
    }
    app.quran.reciter = (app.quran.reciter + 1) % RECITERS.len();
    app.quran.who_shown = app.quran.reciter;
    app.cfg.reciter = app.quran.reciter;
    app.cfg.save();
    let (s, a) = app.cfg.position();
    load_surah(app, s, a, 0);
}

pub fn set_reciter(app: &mut App, n: usize) {
    app.quran.reciter = n;
    app.quran.who_shown = n;
    app.cfg.reciter = n;
    app.cfg.save();
    if app.quran.open {
        let (s, a) = app.cfg.position();
        load_surah(app, s, a, 0);
    }
}
