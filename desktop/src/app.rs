//! App state and timing rules: the clock, prayer countdown and celebration, adhan, opening
//! aya, rest screen, idle Quran, weather and background photos.

use crate::assets::{self, Daily, DailyItem, Mosque};
use crate::audio::{Event as AudioEvent, Player};
use crate::config::Config;
use crate::gfx::Svgs;
use crate::prayer::{self, HijriInfo, CITIES};
use crate::quran::Quran;
use crate::text::TextEngine;
use crate::tv::{self, Remote};
use chrono::{DateTime, Local, NaiveDate, Timelike};
use egui::{ColorImage, Pos2, Rect, TextureHandle, TextureOptions, Vec2};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

pub const PHOTO_MINUTES: i64 = 10;
pub const INTRO_SECONDS: f64 = 15.0;
pub const ADHAN_AFTER_SECONDS: f64 = 60.0;
pub const DEMO_SECONDS: f64 = 30.0;
pub const TOAST_SECONDS: f64 = 2.5;

pub struct Photo {
    pub tex: TextureHandle,
    pub small: TextureHandle,
    pub size: Vec2,
    pub index: usize,
}

#[derive(Clone, Copy, PartialEq)]
pub enum CardAnim {
    None,
    Due(f64),
    FlipOut(f64),
    FlipIn(f64),
}

pub struct Celebration {
    pub start: f64,
    pub name: usize,
    pub demo: bool,
    pub flipped: bool,
}

pub struct AdhanScreen {
    pub name: usize,
    pub time: String,
    pub since: f64,
    /// When the recording ended (the screen closes a minute later).
    pub ended: Option<f64>,
    pub demo: bool,
}

pub struct Intro {
    pub start: f64,
    pub aya: bool,
    pub item: DailyItem,
}

pub struct Burst {
    pub center: Pos2,
    pub start: f64,
}

pub struct Wave {
    pub center: Pos2,
    pub start: f64,
    pub launch: Option<(String, String)>,
    pub launched: bool,
}

pub struct Screenshot {
    pub path: PathBuf,
    pub frames: u64,
    pub asked: bool,
}

pub struct App {
    pub dir: PathBuf,
    pub cfg: Config,
    pub text: TextEngine,
    pub svgs: Svgs,
    pub mosques: Vec<Mosque>,
    pub daily: Daily,
    pub hijri_table: Vec<(i64, u32, NaiveDate)>,
    pub hijri: HijriInfo,
    hijri_day: Option<NaiveDate>,

    pub photos: [Option<Photo>; 2],
    pub front: usize,
    pub fade_start: f64,
    pub enter_start: f64,
    shown_slot: i64,
    photo_tx: Sender<(usize, usize)>,
    photo_rx: Receiver<(usize, ColorImage, ColorImage)>,
    photo_tries: usize,
    pub faces: Vec<Option<TextureHandle>>,
    pub logo: Option<TextureHandle>,

    pub weather: Option<(String, i64, bool)>,
    weather_hour: i64,
    weather_rx: Receiver<Option<(String, i64, bool)>>,
    weather_tx: Sender<Option<(String, i64, bool)>>,

    // Prayer cards
    pub cards_next: usize,
    pub cards_label: String,
    next_shown: String,
    pending: Option<(DateTime<Local>, usize)>,
    pub celebration: Option<Celebration>,
    pub card_anim: CardAnim,
    pub bursts: Vec<Burst>,
    pub waves: Vec<Wave>,

    // Overlays
    pub adhan: Option<AdhanScreen>,
    pub adhan_player: Player,
    pub intro: Option<Intro>,
    pub city_open: bool,
    pub settings_open: bool,
    pub remote_open: bool,
    pub toast: Option<(String, f64)>,

    pub quran: Quran,
    /// The surah list (commit 3a6dc84): names, open, scroll, and where the card's name button is.
    pub surah_names: Vec<(String, String, usize)>,
    pub surah_list: bool,
    pub list_scroll: f32,
    pub qname_rect: Option<Rect>,
    /// "  ·  الجمعة 13:30" after the Hijri date (index.html showHijri, commit aa4f3a4).
    pub jumuah_line: String,
    jumuah_stamp: i64,
    official_refreshed: f64,
    pub buddy: crate::buddy::Buddy,
    pub remote: Remote,
    pub relay: crate::relay::Relay,
    relay_reported: i64,
    pub remote_fields: crate::panels::RemoteFields,

    last_use: f64,
    last_pointer: Option<Pos2>,
    pub screenshot: Option<Screenshot>,
    pub now: DateTime<Local>,
    pub time: f64,
    pub adhan_bytes: Arc<Vec<u8>>,
    pub earth_minute: i64,
    pub earth_svg: String,
    fullscreen_applied: Option<bool>,
    /// A screen to open at start (for checks): intro, adhan, quran, events, rest, settings, remote.
    show: Option<String>,
    /// Quran card and events card state last frame, and when one of them last changed.
    shown_state: (bool, bool),
    changed_at: f64,
    run_for: Option<f64>,
    frames_drawn: u64,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, screenshot: Option<PathBuf>, show: Option<String>, run_for: Option<f64>) -> Self {
        let dir = assets::asset_dir();
        let cfg = Config::load();
        prayer::set_jumuah(&cfg.jumuah_time);
        prayer::load_official();
        let text = TextEngine::new(&dir.join("fonts"));
        let mosques = assets::mosques(&dir);
        let daily = assets::daily(&dir);
        let hijri_table = assets::hijri_table(&dir);
        let surah_names = assets::surah_names(&dir);

        // Photos are decoded away from the window.
        let (photo_tx, req_rx) = channel::<(usize, usize)>();
        let (img_tx, photo_rx) = channel();
        {
            let dir = dir.clone();
            let list: Vec<String> = mosques.iter().map(|m| m.url.clone()).collect();
            std::thread::spawn(move || {
                for (slot, idx) in req_rx {
                    let Some(url) = list.get(idx) else { continue };
                    let path = dir.join(url);
                    let Ok(img) = image::open(&path) else {
                        let _ = img_tx.send((idx, ColorImage::new([1, 1], egui::Color32::BLACK), ColorImage::new([0, 0], egui::Color32::BLACK)));
                        continue;
                    };
                    let big = img.resize(2560, 2560, image::imageops::FilterType::Triangle);
                    let small = img.resize(96, 96, image::imageops::FilterType::Triangle).blur(1.2);
                    let to = |i: image::DynamicImage| {
                        let r = i.to_rgba8();
                        ColorImage::from_rgba_unmultiplied([r.width() as usize, r.height() as usize], r.as_raw())
                    };
                    let _ = slot;
                    let _ = img_tx.send((idx, to(big), to(small)));
                }
            });
        }

        let ctx = &cc.egui_ctx;
        let load = |p: PathBuf, max: u32| assets::load_image(&p, max).map(|img| ctx.load_texture("img", img, TextureOptions::LINEAR));
        let faces = crate::quran::RECITERS
            .iter()
            .map(|r| r.pic.and_then(|p| load(dir.join(p), 256)))
            .collect();
        let logo = load(dir.join("logo.png"), 256);
        let adhan_bytes = Arc::new(std::fs::read(dir.join("adhan.mp3")).unwrap_or_default());

        let remote = Remote::start(
            tv::Settings {
                ip: cfg.tv_ip.clone(),
                mac: cfg.tv_mac.clone(),
                open_home: cfg.tv_open_home,
                play_limit: cfg.tv_play_limit,
                play_minutes: cfg.play_minutes,
                rest_minutes: cfg.rest_minutes,
                adhan_seconds: cfg.adhan_seconds,
            },
            adhan_bytes.clone(),
        );
        let (weather_tx, weather_rx) = channel();
        let weather = cfg.weather.clone();
        let quran = Quran::new(&cfg);
        let remote_fields = crate::panels::RemoteFields::new(&cfg);
        let relay = crate::relay::Relay::start(
            crate::relay::Settings {
                url: cfg.relay_url.clone(),
                token: cfg.relay_token.clone(),
                // checks never connect out
                enabled: cfg.relay_enabled && !crate::config::READ_ONLY.load(std::sync::atomic::Ordering::Relaxed),
            },
            remote.sender(),
            remote.status.clone(),
            remote.settings.clone(),
        );
        let mut app = App {
            dir,
            cfg,
            text,
            svgs: Svgs::default(),
            mosques,
            daily,
            hijri_table,
            hijri: HijriInfo::default(),
            hijri_day: None,
            photos: [None, None],
            front: 0,
            fade_start: -10.0,
            enter_start: 0.0,
            shown_slot: -1,
            photo_tx,
            photo_rx,
            photo_tries: 0,
            faces,
            logo,
            weather,
            weather_hour: -1,
            weather_rx,
            weather_tx,
            cards_next: 0,
            cards_label: String::new(),
            next_shown: String::new(),
            pending: None,
            celebration: None,
            card_anim: CardAnim::None,
            bursts: Vec::new(),
            waves: Vec::new(),
            adhan: None,
            adhan_player: Player::new(),
            intro: None,
            city_open: false,
            settings_open: false,
            remote_open: false,
            toast: None,
            quran,
            surah_names,
            surah_list: false,
            list_scroll: 0.0,
            qname_rect: None,
            jumuah_line: String::new(),
            jumuah_stamp: -1,
            official_refreshed: -1e9,
            buddy: crate::buddy::Buddy::new(),
            remote,
            relay,
            relay_reported: -1,
            remote_fields,
            last_use: 0.0,
            last_pointer: None,
            screenshot: screenshot.map(|path| Screenshot { path, frames: 0, asked: false }),
            now: Local::now(),
            time: 0.0,
            adhan_bytes,
            earth_minute: -1,
            earth_svg: String::new(),
            fullscreen_applied: None,
            show: None,
            shown_state: (false, false),
            changed_at: 0.0,
            run_for: None,
            frames_drawn: 0,
        };
        if app.cfg.intro && app.screenshot.is_none() && show.is_none() {
            app.show_intro();
        }
        app.show = show;
        app.run_for = run_for;
        app
    }

    pub fn city(&self) -> (&'static str, f64, f64) {
        CITIES[self.cfg.city]
    }

    pub fn toast(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), self.time));
    }

    pub fn now_ms(&self) -> i64 {
        self.now.timestamp_millis()
    }

    /// Once a second in the TV app (render()); here every frame, cheaply.
    fn tick(&mut self) {
        let (_, lat, lng) = self.city();
        let now = self.now;
        let (next, target, times) = prayer::next_prayer(now, lat, lng);
        let left = ((target - now).num_milliseconds() as f64 / 1000.0).ceil().max(0.0) as i64;
        self.cards_label = format!("next in {}h {:02}m {:02}s", left / 3600, (left / 60) % 60, left % 60);
        if let Some((at, name)) = self.pending {
            let since = (now - at).num_milliseconds();
            if since >= 0 && since < 60_000 {
                self.celebrate(name, false);
            }
        }
        self.pending = Some((target, next));
        let _ = times;

        let key = format!("{}:{}", self.cfg.city, next);
        if self.celebration.is_none() && key != self.next_shown {
            // Rebuild only when the next prayer changes, so the entrance runs once.
            self.next_shown = key;
            self.cards_next = next;
        }

        // What the Mac tells the phone, once a second.
        if now.timestamp() != self.relay_reported {
            self.relay_reported = now.timestamp();
            let day = now.date_naive();
            let prayers: Vec<serde_json::Value> = times
                .iter()
                .enumerate()
                .map(|(i, t)| serde_json::json!({"name": prayer::name(i, day), "ar": prayer::ar_name(i, day), "time": format!("{:02}:{:02}", t.hour(), t.minute())}))
                .collect();
            *self.relay.report.lock().unwrap() = serde_json::json!({
                "city": CITIES[self.cfg.city].0,
                "prayers": prayers,
                "next": {"name": prayer::name(next, target.date_naive()), "time": format!("{:02}:{:02}", target.hour(), target.minute()), "in": self.cards_label},
                "hijri": format!("{}{}", self.hijri.line, self.jumuah_line),
            });
        }
        // Official times: fetched at start and every 6 hours (index.html refreshHabous).
        if self.time - self.official_refreshed > 6.0 * 3600.0 && self.screenshot.is_none() {
            self.official_refreshed = self.time;
            prayer::refresh_official();
        }
        // The next Jumu'ah time, refreshed each minute.
        let stamp = self.cfg.city as i64 * 100_000_000 + now.timestamp() / 60;
        if stamp != self.jumuah_stamp {
            self.jumuah_stamp = stamp;
            let j = prayer::next_jumuah(now, lat, lng);
            self.jumuah_line = format!("  ·  الجمعة {:02}:{:02}", j.hour(), j.minute());
        }
        let today = now.date_naive();
        if self.hijri_day != Some(today) {
            self.hijri_day = Some(today);
            self.hijri = prayer::hijri(&self.hijri_table, today);
        }

        // A new photo every 10 minutes.
        if !self.mosques.is_empty() {
            let slot = now.timestamp() / (PHOTO_MINUTES * 60);
            if slot != self.shown_slot {
                self.shown_slot = slot;
                self.photo_tries = 0;
                let _ = self.photo_tx.send((0, (slot as usize) % self.mosques.len()));
            }
        }
        // Weather every hour.
        let hour = now.timestamp() / 3600;
        if hour != self.weather_hour {
            self.weather_hour = hour;
            self.fetch_weather();
        }
    }

    pub fn fetch_weather(&mut self) {
        let (_, lat, lng) = self.city();
        let tx = self.weather_tx.clone();
        std::thread::spawn(move || {
            let url = format!("https://api.open-meteo.com/v1/forecast?current_weather=true&latitude={lat}&longitude={lng}");
            let r = ureq::AgentBuilder::new()
                .timeout(std::time::Duration::from_secs(15))
                .build()
                .get(&url)
                .call()
                .ok()
                .and_then(|r| r.into_string().ok())
                .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                .and_then(|v| {
                    let w = v.get("current_weather")?;
                    let temp = w.get("temperature")?.as_f64()?;
                    let code = w.get("weathercode")?.as_i64()?;
                    let day = w.get("is_day").and_then(|d| d.as_i64()).unwrap_or(1) == 1;
                    Some((format!("{}°", crate::prayer::js_round(temp)), code, day))
                });
            let _ = tx.send(r);
        });
    }

    fn poll_background(&mut self, ctx: &egui::Context) {
        while let Ok((idx, big, small)) = self.photo_rx.try_recv() {
            if big.size == [1, 1] {
                // Could not open it: try the next one (three tries, as on the TV).
                if self.photo_tries < 3 && !self.mosques.is_empty() {
                    self.photo_tries += 1;
                    let _ = self.photo_tx.send((0, (idx + 1) % self.mosques.len()));
                }
                continue;
            }
            let size = Vec2::new(big.size[0] as f32, big.size[1] as f32);
            let tex = ctx.load_texture("photo", big, TextureOptions::LINEAR);
            let small = ctx.load_texture("photo-small", small, TextureOptions::LINEAR);
            let back = 1 - self.front;
            self.photos[back] = Some(Photo { tex, small, size, index: idx });
            self.front = back;
            self.fade_start = self.time;
            self.enter_start = self.time;
        }
        while let Ok(w) = self.weather_rx.try_recv() {
            if let Some(w) = w {
                self.weather = Some(w.clone());
                self.cfg.weather = Some(w);
                self.cfg.save();
            } else {
                self.weather = None;
            }
        }
        // PS5 limit from the TV monitor.
        let rest = self.remote.status.lock().unwrap().rest_until.take();
        if let Some(r) = rest {
            self.cfg.rest_until = r;
            self.cfg.save();
        }
    }

    pub fn current_mosque(&self) -> Option<&Mosque> {
        self.photos[self.front].as_ref().and_then(|p| self.mosques.get(p.index))
    }

    /// Prayer time: the card jumps, flips to the next prayer, then the adhan screen opens.
    pub fn celebrate(&mut self, name: usize, demo: bool) {
        if self.celebration.is_some() {
            return;
        }
        self.celebration = Some(Celebration { start: self.time, name, demo, flipped: false });
        self.card_anim = CardAnim::Due(self.time);
        self.cards_label = "It's time!".into();
        self.burst_from_card();
    }

    fn burst_from_card(&mut self) {
        self.bursts.push(Burst { center: Pos2::new(f32::NAN, f32::NAN), start: self.time });
    }

    fn run_celebration(&mut self) {
        let Some(c) = &self.celebration else { return };
        let t = self.time - c.start;
        let (name, demo, flipped) = (c.name, c.demo, c.flipped);
        if t < 2.0 {
            self.cards_label = "It's time!".into();
        } else if t < 2.5 {
            if !matches!(self.card_anim, CardAnim::FlipOut(_)) {
                self.card_anim = CardAnim::FlipOut(self.time);
            }
            self.cards_label = "It's time!".into();
        } else if !flipped {
            let (_, lat, lng) = self.city();
            let (mut next, _, _) = prayer::next_prayer(self.now, lat, lng);
            if demo {
                next = (next + 1) % 5;
            } else {
                self.next_shown = format!("{}:{}", self.cfg.city, next);
            }
            self.cards_next = next;
            self.card_anim = CardAnim::FlipIn(self.time);
            self.cards_label = "next up".into();
            self.burst_from_card();
            if let Some(c) = &mut self.celebration {
                c.flipped = true;
            }
        } else if t < 4.5 {
            self.cards_label = "next up".into();
        } else {
            self.celebration = None;
            if demo {
                // the demo card goes back to the real next prayer afterwards
                self.next_shown.clear();
            }
            self.start_adhan(name, demo);
        }
    }

    pub fn start_adhan(&mut self, name: usize, demo: bool) {
        self.hide_intro();
        self.stop_adhan();
        crate::quran::close(self);
        let t = Local::now();
        self.adhan = Some(AdhanScreen { name, time: format!("{:02}:{:02}", t.hour(), t.minute()), since: self.time, ended: None, demo });
        if self.cfg.adhan_here {
            let dir = self.dir.clone();
            self.adhan_player.load("adhan.mp3", &dir, 0.0);
        }
        if !demo && self.cfg.tv_adhan && !self.cfg.tv_ip.is_empty() {
            self.remote.send(tv::Cmd::Adhan(prayer::name(name, self.now.date_naive()).to_string()));
        }
    }

    pub fn stop_adhan(&mut self) {
        self.adhan_player.stop();
        if let Some(a) = self.adhan.take() {
            if a.demo {
                self.next_shown.clear();
            }
        }
    }

    fn run_adhan(&mut self) {
        match self.adhan_player.poll() {
            Some(AudioEvent::Failed(_, _)) => {
                self.toast("Could not load the adhan");
                if let Some(a) = &mut self.adhan {
                    a.ended = Some(self.time);
                }
            }
            _ => {}
        }
        let Some(a) = &mut self.adhan else { return };
        if a.ended.is_none() && self.adhan_player.has_track() && self.adhan_player.finished() {
            a.ended = Some(self.time);
        }
        if a.ended.is_none() && !self.cfg.adhan_here && self.time - a.since > 5.0 {
            a.ended = Some(self.time);
        }
        let close = (a.demo && self.time - a.since > DEMO_SECONDS)
            || a.ended.map(|e| self.time - e > ADHAN_AFTER_SECONDS).unwrap_or(false);
        if close {
            self.stop_adhan();
        }
    }

    /// Opening screen with today's aya or dua: alternates daily, closes itself after 15 seconds.
    pub fn show_intro(&mut self) {
        if self.adhan.is_some() {
            return;
        }
        let now = Local::now();
        let local_ms = now.timestamp_millis() + now.offset().local_minus_utc() as i64 * 1000;
        let day = local_ms.div_euclid(86_400_000);
        let aya = day % 2 == 0;
        let list = if aya { &self.daily.aya } else { &self.daily.dua };
        if list.is_empty() {
            return;
        }
        let item = list[((day / 2) as usize) % list.len()].clone();
        self.intro = Some(Intro { start: self.time, aya, item });
    }

    pub fn hide_intro(&mut self) {
        self.intro = None;
    }

    pub fn resting(&self) -> bool {
        self.cfg.rest_until > self.now_ms()
    }

    /// Left alone for 15 minutes on this screen, the app starts reading the Quran.
    fn idle_quran(&mut self, ctx: &egui::Context) {
        let (pos, any) = ctx.input(|i| {
            let any = !i.events.is_empty() && i.events.iter().any(|e| matches!(e, egui::Event::Key { .. } | egui::Event::PointerButton { .. } | egui::Event::MouseWheel { .. } | egui::Event::Text(_)));
            (i.pointer.latest_pos(), any)
        });
        let moved = pos.is_some() && pos != self.last_pointer;
        self.last_pointer = pos;
        if any || moved {
            self.last_use = self.time;
        }
        let busy = self.intro.is_some() || self.adhan.is_some() || self.resting();
        if busy {
            self.last_use = self.time;
        } else if self.cfg.idle_minutes > 0
            && !self.quran.open
            && self.time - self.last_use >= self.cfg.idle_minutes as f64 * 60.0
        {
            crate::quran::open(self);
        }
    }

    fn keys(&mut self, ctx: &egui::Context) {
        use egui::Key;
        let (esc, space, full) = ctx.input(|i| {
            (i.key_pressed(Key::Escape), i.key_pressed(Key::Space), i.key_pressed(Key::F11) || (i.key_pressed(Key::F) && i.modifiers.command) )
        });
        if ctx.wants_keyboard_input() {
            return;
        }
        if esc {
            // Back on the remote: the topmost thing closes.
            if self.intro.is_some() {
                self.hide_intro();
            } else if self.surah_list && self.adhan.is_none() {
                self.surah_list = false;
            } else if self.adhan.is_some() {
                self.stop_adhan();
            } else if self.remote_open || self.settings_open || self.city_open {
                self.remote_open = false;
                self.settings_open = false;
                self.city_open = false;
            } else if self.quran.open {
                crate::quran::shut(self);
            } else if self.cfg.events_open {
                self.set_events(false);
            } else if self.cfg.fullscreen {
                self.cfg.fullscreen = false;
                self.cfg.save();
            }
        }
        if space && self.intro.is_none() && self.adhan.is_none() {
            crate::quran::button(self);
        }
        if full {
            self.cfg.fullscreen = !self.cfg.fullscreen;
            self.cfg.save();
        }
    }

    pub fn set_events(&mut self, open: bool) {
        self.cfg.events_open = open;
        self.cfg.save();
    }

    pub fn set_city(&mut self, n: usize) {
        self.cfg.city = n;
        self.cfg.save();
        self.weather = None;
        self.pending = None;
        self.next_shown.clear();
        self.fetch_weather();
    }

    /// Opens something on the TV (PS5, Live TV) after the wave animation.
    pub fn launch_on_tv(&mut self, center: Pos2, app: &str, label: &str) {
        crate::quran::close(self);
        self.waves.push(Wave { center, start: self.time, launch: Some((app.to_string(), label.to_string())), launched: false });
    }

    fn run_waves(&mut self) {
        let mut todo = Vec::new();
        for w in self.waves.iter_mut() {
            if !w.launched && self.time - w.start > 0.6 {
                w.launched = true;
                if let Some(l) = w.launch.clone() {
                    todo.push(l);
                }
            }
        }
        for (app, label) in todo {
            if self.cfg.tv_ip.is_empty() {
                self.toast(format!("{label} opens on your TV: set it up in the TV remote"));
            } else {
                self.remote.send(tv::Cmd::Launch(app, label));
            }
        }
        let t = self.time;
        self.waves.retain(|w| t - w.start < 2.3);
        self.bursts.retain(|b| t - b.start < 1.4);
    }

    fn screenshot(&mut self, ctx: &egui::Context) {
        let Some(s) = &mut self.screenshot else { return };
        s.frames += 1;
        // About 120 frames, and once the photo is in and the entrance has played.
        let settled = self.photos[self.front].is_some() && self.time - self.enter_start > 1.8;
        if s.frames >= 120 && (settled || self.time > 12.0) && !s.asked {
            s.asked = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        let shot = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None })
        });
        if let Some(img) = shot {
            let path = s.path.clone();
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let [w, h] = img.size;
            let mut buf = Vec::with_capacity(w * h * 4);
            for p in &img.pixels {
                let [r, g, b, _] = p.to_array();
                buf.extend_from_slice(&[r, g, b, 255]);
            }
            if let Some(rgba) = image::RgbaImage::from_raw(w as u32, h as u32, buf) {
                match rgba.save(&path) {
                    Ok(_) => eprintln!("saved {}", path.display()),
                    Err(e) => eprintln!("could not save {}: {e}", path.display()),
                }
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// Draws only as often as what's on screen needs, instead of at the display's full rate
    /// (up to 120 times a second on newer Macs), which kept the computer busy and hot.
    fn schedule_repaint(&mut self, ctx: &egui::Context) {
        use std::time::Duration;
        if let Some(secs) = self.run_for {
            self.frames_drawn += 1;
            if self.time >= secs {
                eprintln!("frames drawn: {} in {:.1} s", self.frames_drawn, self.time);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if self.screenshot.is_some() {
            ctx.request_repaint(); // a check counts frames: keep them coming
            return;
        }
        let t = self.time;
        let state = (self.quran.open, self.cfg.events_open);
        if state != self.shown_state {
            self.shown_state = state;
            self.changed_at = t;
        }
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        // Quick movements: the prayer-time celebration, stars, the wave, the little friend,
        // the opening aya rising, the adhan screen arriving, a new photo fading in, a card opening.
        let fast = self.celebration.is_some()
            || !self.bursts.is_empty()
            || !self.waves.is_empty()
            || self.buddy.active()
            || self.intro.as_ref().map(|i| t - i.start < 2.5).unwrap_or(false)
            || self.adhan.as_ref().map(|a| t - a.since < 1.2).unwrap_or(false)
            || t - self.fade_start < 1.5
            || t - self.enter_start < 2.0
            || t - self.changed_at < 1.0
            || self.toast.is_some()
            || matches!(self.card_anim, CardAnim::FlipIn(_) | CardAnim::FlipOut(_) | CardAnim::Due(_));
        let ms = if minimized {
            1000 // nothing to see: just keep the clock, prayer times and recitation going
        } else if fast {
            25
        } else if self.quran.playing() {
            33 // the word highlight moves a few times a second
        } else if focused {
            40 // clock, countdown, news ticker and gentle pulses
        } else {
            50
        };
        // egui takes one predicted frame off the delay; add it back so the rate is what we ask.
        let predicted = ctx.input(|i| i.predicted_dt).clamp(0.0, 0.05);
        ctx.request_repaint_after(Duration::from_millis(ms) + Duration::from_secs_f32(predicted));
    }

    pub fn earth(&mut self) -> &str {
        let minute = self.now.timestamp() / 60;
        if minute != self.earth_minute || self.earth_svg.is_empty() {
            self.earth_minute = minute;
            let land = std::fs::read_to_string(self.dir.join("earth_land.txt")).unwrap_or_default();
            let ice = std::fs::read_to_string(self.dir.join("earth_ice.txt")).unwrap_or_default();
            let (night, sun) = prayer::night_and_sun(self.now);
            let (_, lat, lng) = self.city();
            let here = prayer::on_map(lat, lng);
            self.earth_svg = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-1010 -1010 2020 2020"><defs><clipPath id="e"><circle r="1000"/></clipPath></defs><g clip-path="url(#e)"><circle r="1000" fill="#2f93a0"/><path d="{land}" fill="#f0dfb4"/><path d="{ice}" fill="#ffffff"/><path d="{night}" fill-rule="evenodd" fill="#0c1a2b" fill-opacity="0.58"/><g fill="none" stroke="#f6ead0" stroke-opacity="0.28" stroke-width="3"><circle r="370"/><circle r="500"/><circle r="630"/></g></g><circle cx="{sx:.1}" cy="{sy:.1}" r="92" fill="#ffb52e" fill-opacity="0.35"/><circle cx="{sx:.1}" cy="{sy:.1}" r="60" fill="#ffb52e"/><circle cx="{hx:.1}" cy="{hy:.1}" r="22" fill="#d8402b" stroke="#ffffff" stroke-width="7"/></svg>"##,
                sx = sun.0,
                sy = sun.1,
                hx = here.0,
                hy = here.1
            );
        }
        &self.earth_svg
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.now = Local::now();
        self.time = ctx.input(|i| i.time);
        self.text.begin_frame(ctx.pixels_per_point());
        if self.fullscreen_applied != Some(self.cfg.fullscreen) {
            if self.fullscreen_applied.is_some() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.cfg.fullscreen));
            }
            self.fullscreen_applied = Some(self.cfg.fullscreen);
        }

        self.poll_background(ctx);
        if let Some(show) = self.show.take() {
            match show.as_str() {
                "intro" => self.show_intro(),
                "adhan" => self.start_adhan(0, true),
                "celebrate" => self.celebrate(self.cards_next, true),
                "buddy" => {
                    let win = ctx.screen_rect();
                    self.buddy.call(self.time, win.height() / L::new(win).u);
                }
                "quran" => crate::quran::open(self),
                "surahs" => {
                    crate::quran::open(self);
                    self.surah_list = true;
                    self.list_scroll = -1.0;
                }
                "events" => self.cfg.events_open = true,
                "rest" => self.cfg.rest_until = self.now_ms() + 9 * 60_000,
                "settings" => self.settings_open = true,
                "remote" => self.remote_open = true,
                "cities" => self.city_open = true,
                _ => {}
            }
        }
        self.tick();
        self.run_celebration();
        self.run_adhan();
        crate::quran::update(self);
        {
            let win = ctx.screen_rect();
            let height_vw = win.height() / L::new(win).u;
            let overlay = self.intro.is_some() || self.adhan.is_some() || self.resting() || self.celebration.is_some() || self.surah_list;
            self.buddy.update(self.time, overlay, self.quran.open, self.cfg.buddy, height_vw);
            if self.buddy.pressed {
                self.buddy.pressed = false;
                if !self.quran.open {
                    crate::quran::open(self);
                }
            }
        }
        self.run_waves();
        if let Some(i) = &self.intro {
            if self.time - i.start >= INTRO_SECONDS {
                self.intro = None;
            }
        }
        if let Some((_, at)) = &self.toast {
            if self.time - at > TOAST_SECONDS + 0.3 {
                self.toast = None;
            }
        }
        self.keys(ctx);
        self.idle_quran(ctx);

        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(crate::gfx::hex(0x05080c))).show(ctx, |ui| {
            let rect = ui.max_rect();
            self.draw(ui, rect);
        });
        crate::panels::show(self, ctx);

        self.screenshot(ctx);
        self.schedule_repaint(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.cfg.save();
    }
}

/// Placement in "vw" units of a 16:9 stage centred in the window, like the TV page.
#[derive(Clone, Copy)]
pub struct L {
    pub win: Rect,
    pub x0: f32,
    pub w: f32,
    pub u: f32,
}

impl L {
    pub fn new(win: Rect) -> L {
        let w = win.width().min(win.height() * 16.0 / 9.0);
        L { win, x0: win.center().x - w / 2.0, w, u: w / 100.0 }
    }
    pub fn v(&self, vw: f32) -> f32 {
        vw * self.u
    }
    pub fn left(&self, vw: f32) -> f32 {
        self.x0 + vw * self.u
    }
    pub fn right(&self, vw: f32) -> f32 {
        self.x0 + self.w - vw * self.u
    }
    pub fn top(&self, vw: f32) -> f32 {
        self.win.top() + vw * self.u
    }
    pub fn bottom(&self, vw: f32) -> f32 {
        self.win.bottom() - vw * self.u
    }
    pub fn cx(&self) -> f32 {
        self.x0 + self.w / 2.0
    }
}
