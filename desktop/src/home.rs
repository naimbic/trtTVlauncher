//! Drawing the home screen and its overlays, placed in the TV page's own "vw" units.

use crate::app::{App, CardAnim, L};
use crate::gfx::{self, fade, hex, icons, rgba};
use crate::prayer::{self, CITIES};
use crate::quran::{self, RECITERS};
use crate::text::{Font, HAlign, Style};
use chrono::{Datelike, Timelike};
use egui::epaint::Mesh;
use egui::{Color32, CursorIcon, Painter, Pos2, Rect, Sense, TextureId, Ui, Vec2};

const DARK: u32 = 0x0b1118;
const SKY: u32 = 0x9fd8ff;
const GOLD: u32 = 0xffd86b;
const CREAM: u32 = 0xffe7a3;

/// CSS cubic-bezier easing.
pub fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let bx = |s: f32| 3.0 * (1.0 - s).powi(2) * s * x1 + 3.0 * (1.0 - s) * s * s * x2 + s * s * s;
    let by = |s: f32| 3.0 * (1.0 - s).powi(2) * s * y1 + 3.0 * (1.0 - s) * s * s * y2 + s * s * s;
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bx(mid) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    by((lo + hi) / 2.0)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Progress 0..1 of an animation of `dur` seconds that began `delay` after `start`.
fn prog(now: f64, start: f64, delay: f64, dur: f64) -> f32 {
    ((now - start - delay) / dur).clamp(0.0, 1.0) as f32
}

/// The "beat" animation: opacity 1 -> .55 -> 1.
fn beat(time: f64, period: f64) -> f32 {
    let p = ((time % period) / period) as f32;
    let s = (1.0 - (p * std::f32::consts::TAU).cos()) / 2.0;
    1.0 - 0.45 * s
}

fn rgb_a(h: u32, a: f32) -> Color32 {
    fade(hex(h), a)
}

fn line_mesh(a: Pos2, b: Pos2, width: f32, color: Color32) -> Mesh {
    let d = (b - a).normalized();
    let n = Vec2::new(-d.y, d.x) * width / 2.0;
    let mut m = Mesh::default();
    m.colored_vertex(a + n, color);
    m.colored_vertex(b + n, color);
    m.colored_vertex(b - n, color);
    m.colored_vertex(a - n, color);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    m
}

fn outline_mesh(pts: &[Pos2], width: f32, color: Color32) -> Vec<Mesh> {
    (0..pts.len()).map(|i| line_mesh(pts[i], pts[(i + 1) % pts.len()], width, color)).collect()
}

impl App {
    fn hit(&self, ui: &Ui, id: &str, rect: Rect, enabled: bool) -> (bool, bool) {
        if !enabled {
            return (false, false);
        }
        let r = ui.interact(rect, ui.id().with(id), Sense::click());
        if r.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        (r.hovered(), r.clicked())
    }

    fn cover(&self, win: Rect, size: Vec2) -> (Pos2, Vec2) {
        let scale = (win.width() / size.x).max(win.height() / size.y);
        let s = size * scale;
        (win.center() - s / 2.0, s)
    }

    fn small_photo(&self, win: Rect) -> Option<(TextureId, Pos2, Vec2)> {
        let p = self.photos[self.front].as_ref()?;
        let (off, s) = self.cover(win, p.size);
        Some((p.small.id(), off, s))
    }

    /// The frosted glass card of the TV app: the photo behind it, tiny and stretched, under a
    /// light gradient; white when highlighted. Returned as meshes so a card can be animated.
    fn glass(&self, l: &L, rect: Rect, radius: f32, white: f32, pill: bool, alpha: f32, tint: Option<(Color32, Color32)>) -> Vec<Mesh> {
        let mut meshes = Vec::new();
        meshes.push(gfx::glow_mesh(rect, radius, l.v(1.8), Vec2::new(0.0, l.v(0.6)), rgba(0, 0, 0, 0.16 * alpha)));
        if pill {
            meshes.push(gfx::rounded_mesh(rect, radius, |_| rgba(255, 255, 255, 0.1 * alpha), None));
        }
        if let Some((tex, off, s)) = self.small_photo(l.win) {
            let uv = move |q: Pos2| Pos2::new((q.x - off.x) / s.x, (q.y - off.y) / s.y);
            meshes.push(gfx::rounded_mesh(rect, radius, |_| fade(Color32::WHITE, 0.75 * alpha), Some((tex, &uv))));
        }
        let (a, b) = tint.unwrap_or((rgba(255, 255, 255, 0.2), rgba(12, 20, 32, 0.42)));
        let deg = if tint.is_some() { 180.0 } else { 160.0 };
        let stops = [(0.0, fade(a, alpha)), (1.0, fade(b, alpha))];
        meshes.push(gfx::rounded_mesh(rect, radius, gfx::css_linear(rect, deg, &stops), None));
        if white > 0.0 {
            meshes.push(gfx::rounded_mesh(rect, radius, |_| rgba(255, 255, 255, 0.82 * white * alpha), None));
        }
        if pill {
            meshes.extend(outline_mesh(&gfx::rounded_points(rect, radius), 1.0, rgba(255, 255, 255, 0.28 * alpha)));
        }
        // inset 0 1px 0 rgba(255,255,255,.3)
        meshes.push(line_mesh(
            Pos2::new(rect.left() + radius * 0.8, rect.top() + 1.0),
            Pos2::new(rect.right() - radius * 0.8, rect.top() + 1.0),
            1.0,
            rgba(255, 255, 255, 0.3 * alpha),
        ));
        meshes
    }

    fn paint_glass(&self, p: &Painter, l: &L, rect: Rect, radius: f32, white: f32, pill: bool, alpha: f32) {
        for m in self.glass(l, rect, radius, white, pill, alpha, None) {
            p.add(m);
        }
    }

    pub fn draw(&mut self, ui: &mut Ui, win: Rect) {
        let p = ui.painter().clone();
        let l = L::new(win);
        let ppp = ui.ctx().pixels_per_point();
        let t = self.time;
        let overlay = self.intro.is_some() || self.adhan.is_some();
        let live = !overlay;
        let reading = ui.ctx().animate_bool_with_time(egui::Id::new("reading"), self.quran.open, 0.6);
        let r = bezier(0.3, 1.2, 0.4, 1.0, reading);

        // ---- Background photo, crossfading over 1.2 s.
        let fade_p = prog(t, self.fade_start, 0.0, 1.2);
        for (k, idx) in [1 - self.front, self.front].into_iter().enumerate() {
            if let Some(ph) = &self.photos[idx] {
                // Once the new photo has faded in, the old one underneath isn't drawn any more.
                if k == 0 && fade_p >= 1.0 {
                    continue;
                }
                let a = if k == 1 { fade_p } else { 1.0 };
                let (off, s) = self.cover(win, ph.size);
                p.image(ph.tex.id(), Rect::from_min_size(off, s), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), fade(Color32::WHITE, a));
            }
        }
        if self.photos[self.front].is_none() {
            gfx::gradient(&p, win, &[(0.0, hex(0x0b1620)), (1.0, hex(0x05080c))], true);
        }
        // .shade and .side
        gfx::gradient(&p, win, &[(0.0, rgba(3, 7, 12, 0.55)), (0.3, rgba(3, 7, 12, 0.0)), (0.55, rgba(3, 7, 12, 0.25)), (1.0, rgba(3, 7, 12, 0.92))], true);
        gfx::gradient(&p, Rect::from_min_max(Pos2::new(l.x0, win.top()), Pos2::new(l.left(60.0), win.bottom())), &[(0.0, rgba(3, 7, 12, 0.7)), (1.0, rgba(3, 7, 12, 0.0))], false);
        if l.x0 > win.left() {
            p.rect_filled(Rect::from_min_max(win.min, Pos2::new(l.x0, win.bottom())), 0.0, rgba(3, 7, 12, 0.7));
        }

        self.draw_top(ui, &p, &l, live, r, ppp);
        self.draw_title(&p, &l, r);
        self.draw_quran_card(&p, &l, r);
        if let Some(pill) = self.qname_rect {
            let (_, click) = self.hit(ui, "qname", pill, live && !self.surah_list);
            if click && !self.surah_names.is_empty() {
                self.surah_list = true;
                self.list_scroll = -1.0;
            }
        }
        self.draw_prayers(&p, &l, r);
        self.draw_shortcuts(ui, &p, &l, live, r, ppp);
        self.draw_footer(&p, &l);
        self.draw_effects(&p, &l);
        if self.resting() {
            self.draw_rest(&p, &l, r);
        }
        if self.buddy.active() {
            let mut buddy = std::mem::replace(&mut self.buddy, crate::buddy::Buddy::new());
            buddy.draw(ui, &p, &l, t, live);
            self.buddy = buddy;
        }
        if self.city_open {
            self.draw_cities(ui, &p, &l, live);
        }
        if self.surah_list && self.quran.open {
            self.draw_surahs(ui, &p, &l, live);
        }
        // ---- Overlays, bottom to top: opening aya, adhan.
        if self.intro.is_some() {
            self.draw_intro(ui, &p, &l);
        }
        if self.adhan.is_some() {
            self.draw_adhan(ui, &p, &l, ppp);
        }
        self.draw_toast(&p, &l);
    }

    fn draw_top(&mut self, ui: &Ui, p: &Painter, l: &L, live: bool, r: f32, ppp: f32) {
        let t = self.time;
        let hide = 1.0 - r.clamp(0.0, 1.0);
        // ---- Crescent button and the events card.
        // showHijri: the crescent always shows; without a countdown only the card is hidden.
        if hide > 0.01 {
            let rect = Rect::from_min_size(Pos2::new(l.left(4.0), l.top(2.4)), Vec2::splat(l.v(5.2)));
            let (hov, click) = self.hit(ui, "hilal", rect, live && r < 0.5);
            if click {
                let open = !self.cfg.events_open;
                self.set_events(open);
            }
            let bg = if hov { rgba(255, 255, 255, 0.85) } else { rgba(11, 21, 48, 0.62) };
            let c = rect.center();
            let rad = rect.width() / 2.0 * if hov { 1.06 } else { 1.0 };
            p.circle_filled(c, rad, fade(bg, hide));
            p.circle_stroke(c, rad, egui::Stroke::new(1.0_f32, rgba(255, 255, 255, 0.28 * hide)));
            let moon = Rect::from_min_size(Pos2::new(rect.left() + l.v(1.2), rect.top() + l.v(1.2)), Vec2::splat(l.v(2.8)));
            self.svgs.icon(p, "hilal", &icons::hilal(), moon, rgb_a(if hov { DARK } else { GOLD }, hide), ppp);
            // Three sparkles circling every 9 s.
            let a = (t % 9.0 / 9.0) as f32 * std::f32::consts::TAU;
            let spots = [(0.5, 0.0, 1.1), (0.97, 0.8, 0.8), (0.03, 0.76, 0.65)];
            for (fx, fy, size) in spots {
                let local = Vec2::new(rect.width() * fx, rect.height() * fy) - rect.size() / 2.0;
                let rot = egui::emath::Rot2::from_angle(a) * local;
                gfx::star(p, c + rot, l.v(size), 4, 0.0, rgb_a(0xfff3c4, hide));
            }
            if let Some(n) = self.hijri.main_left {
                let txt = n.to_string();
                let st = Style::new(Font::Inter, l.v(1.05), 700).lh(1.0);
                let sz = self.text.measure(p.ctx(), &txt, &st);
                let w = (sz.x + l.v(0.7)).max(l.v(1.9));
                let badge = Rect::from_min_size(Pos2::new(rect.right() + l.v(0.9) - w, rect.bottom() + l.v(0.5) - l.v(1.9)), Vec2::new(w, l.v(1.9)));
                p.rect_filled(badge, l.v(1.0), rgb_a(GOLD, hide));
                self.text.draw(p, badge.center(), Vec2::splat(0.5), &txt, &st, rgb_a(0x0b1530, hide));
            }
            if self.hijri.has_main {
                self.draw_events(p, l, hide);
            }
        }

        // ---- Hijri date line.
        if !self.hijri.line.is_empty() {
            let st = Style::new(Font::Cairo, l.v(1.45), 400).lh(1.6);
            let pos = Pos2::new(l.cx(), l.top(6.6));
            let line = format!("{}{}", self.hijri.line, self.jumuah_line);
            self.text.draw(p, pos + Vec2::new(0.0, l.v(0.1)), Vec2::new(0.5, 0.0), &line, &st, rgba(0, 0, 0, 0.45 * hide));
            self.text.draw(p, pos, Vec2::new(0.5, 0.0), &line, &st, fade(hex(0xffe1a0), hide));
        }

        // ---- Clock, weather icon, temperature; date button below.
        let now = self.now;
        let time_s = format!("{:02}:{:02}", now.hour(), now.minute());
        let st = Style::new(Font::Inter, l.v(2.3), 400).lh(1.2);
        let time_sz = self.text.measure(p.ctx(), &time_s, &st);
        let temp = self.weather.as_ref().map(|w| w.0.clone()).unwrap_or_default();
        let temp_sz = if temp.is_empty() { Vec2::ZERO } else { self.text.measure(p.ctx(), &temp, &st) };
        let icon_w = if self.weather.is_some() { l.v(2.2) } else { 0.0 };
        let gap = l.v(1.8);
        let parts = [time_sz.x, icon_w, temp_sz.x];
        let total: f32 = parts.iter().filter(|w| **w > 0.0).map(|w| w + gap).sum::<f32>() - gap;
        let mut x = l.cx() - total / 2.0;
        let y = l.top(2.6);
        let line_h = time_sz.y;
        self.text.draw(p, Pos2::new(x, y), Vec2::ZERO, &time_s, &st, Color32::WHITE);
        x += time_sz.x + gap;
        if let Some((_, code, day)) = self.weather.clone() {
            let rect = Rect::from_min_size(Pos2::new(x, y + line_h / 2.0 - l.v(1.1) + l.v(0.15)), Vec2::splat(l.v(2.2)));
            self.svgs.icon(p, &format!("w{code}{day}"), &icons::weather(code, day), rect, Color32::WHITE, ppp);
            x += icon_w + gap;
            self.text.draw(p, Pos2::new(x, y), Vec2::ZERO, &temp, &st, Color32::WHITE);
        }
        let date = format!("{} · {}", now.format("%A %-d %B"), CITIES[self.cfg.city].0);
        let ds = Style::new(Font::Inter, l.v(1.0), 400).lh(1.2);
        let dsz = self.text.measure(p.ctx(), &date, &ds);
        let drect = Rect::from_center_size(Pos2::new(l.cx(), y + line_h + l.v(0.3) + dsz.y / 2.0 + l.v(0.2)), dsz + Vec2::new(l.v(1.8), l.v(0.4)));
        let (hov, click) = self.hit(ui, "date", drect, live);
        if click {
            self.city_open = !self.city_open;
        }
        let hot = hov || self.city_open;
        if hot {
            p.rect_filled(drect, l.v(2.0), rgba(255, 255, 255, 0.85));
        }
        self.text.draw(p, drect.center(), Vec2::splat(0.5), &date, &ds, if hot { hex(DARK) } else { rgba(255, 255, 255, 0.75) });

        // ---- Right: logo, TV remote, settings.
        let s = l.v(3.2);
        let gear = Rect::from_min_size(Pos2::new(l.right(4.0) - s, l.top(2.6)), Vec2::splat(s));
        let tvb = gear.translate(Vec2::new(-(s + l.v(1.0)), 0.0));
        let logo = tvb.translate(Vec2::new(-(s + l.v(1.0)), 0.0));
        let (hov, click) = self.hit(ui, "logo", logo, live);
        if click {
            crate::quran::close(self);
            ui.ctx().open_url(egui::OpenUrl::new_tab("https://www.trtdigital.ma"));
        }
        p.circle_filled(logo.center(), s / 2.0, Color32::WHITE);
        if let Some(tex) = &self.logo {
            let inner = logo;
            gfx::rounded_fill(p, inner, s / 2.0, |_| Color32::WHITE, Some((tex.id(), &|q: Pos2| Pos2::new((q.x - inner.left()) / inner.width(), (q.y - inner.top()) / inner.height()))));
        }
        if hov {
            p.circle_stroke(logo.center(), s / 2.0 + l.v(0.15), egui::Stroke::new(l.v(0.3), hex(GOLD)));
        }
        for (id, rect, svg) in [("tv", tvb, icons::tv()), ("gear", gear, icons::gear())] {
            let (hov, click) = self.hit(ui, id, rect, live);
            if click {
                if id == "tv" {
                    self.remote_open = !self.remote_open;
                } else {
                    self.settings_open = !self.settings_open;
                }
            }
            let open = if id == "tv" { self.remote_open } else { self.settings_open };
            let hot = hov || open;
            let rr = if hov { rect.expand(rect.width() * 0.03) } else { rect };
            self.paint_glass(p, l, rr, rr.width() / 2.0, if hot { 1.0 } else { 0.0 }, true, 1.0);
            let icon = Rect::from_center_size(rr.center(), Vec2::splat(l.v(1.6)));
            self.svgs.icon(p, id, &svg, icon, if hot { hex(DARK) } else { Color32::WHITE }, ppp);
        }
    }

    fn draw_events(&mut self, p: &Painter, l: &L, hide: f32) {
        let open = p.ctx().animate_bool_with_time(egui::Id::new("events"), self.cfg.events_open, 0.45);
        if open <= 0.001 {
            return;
        }
        let k = if self.cfg.events_open { bezier(0.3, 1.3, 0.4, 1.0, open) } else { open };
        let a = (open / 0.78).min(1.0) * hide;
        let w = l.v(24.0);
        let pad_x = l.v(1.4);
        let big = self.hijri.main_left.map(|n| if n == 0 { "☾".to_string() } else { n.to_string() }).unwrap_or_default();
        let bs = Style::new(Font::Inter, l.v(5.0), 700).lh(1.0);
        let lbl = Style::new(Font::Inter, l.v(1.05), 400).lh(1.3);
        let ars = Style::new(Font::Cairo, l.v(2.3), 700).lh(1.4);
        let row = Style::new(Font::Inter, l.v(1.05), 400).lh(1.9);
        let row_ar = Style::new(Font::Cairo, l.v(1.05), 400).lh(1.9);
        let row_days = Style::new(Font::Inter, l.v(1.05), 600).lh(1.9);
        let small = Style::new(Font::Inter, l.v(0.65), 400).lh(1.3);
        let lbl_h = l.v(1.05) * 1.3;
        let ar_h = l.v(2.3) * 1.4;
        let main_h = l.v(5.0).max(lbl_h + ar_h);
        let rows = self.hijri.next.len() as f32;
        let rh = l.v(1.05) * 1.9;
        let h = l.v(1.0) + main_h + l.v(0.4) + rows * rh + l.v(0.3) + l.v(0.65) * 1.3 + l.v(0.7) + if rows > 0.0 { l.v(0.4) } else { 0.0 };
        let full = Rect::from_min_size(Pos2::new(l.left(4.0), l.top(9.2)), Vec2::new(w, h));
        // It grows out of the crescent (transform-origin: top left).
        let scale = lerp(0.3, 1.0, k);
        let off = Vec2::new(lerp(-l.v(2.0), 0.0, k), lerp(-l.v(3.0), 0.0, k));
        let tf = move |q: Pos2| full.min + off + (q - full.min) * scale;
        let mut meshes = self.glass(l, full, l.v(1.8), 0.0, false, a, None);
        meshes.extend(outline_mesh(&gfx::rounded_points(full.shrink(l.v(0.06)), l.v(1.8)), l.v(0.12), rgba(255, 216, 107, 0.55 * a)));
        let ctx = p.ctx().clone();
        let x = full.left() + pad_x;
        let mut y = full.top() + l.v(1.0);
        let glow = 1.0 - 0.35 * ((1.0 - (((self.time % 3.0) / 3.0) as f32 * std::f32::consts::TAU).cos()) / 2.0);
        let (m, br) = self.text.mesh(&ctx, Pos2::new(x, y + main_h / 2.0), Vec2::new(0.0, 0.5), &big, &bs, rgb_a(GOLD, a * glow));
        meshes.extend(m);
        let tx = br.right() + l.v(1.1);
        let top = y + main_h / 2.0 - (lbl_h + ar_h) / 2.0;
        let label = self.hijri.main_label.clone();
        let (m, _) = self.text.mesh(&ctx, Pos2::new(tx, top), Vec2::ZERO, &label, &lbl, rgba(255, 255, 255, 0.85 * a));
        meshes.extend(m);
        let main_ar = self.hijri.main_ar.clone();
        let (m, _) = self.text.mesh(&ctx, Pos2::new(tx, top + lbl_h), Vec2::ZERO, &main_ar, &ars, fade(Color32::WHITE, a));
        meshes.extend(m);
        y += main_h + l.v(0.4);
        if rows > 0.0 {
            meshes.push(line_mesh(Pos2::new(x, y), Pos2::new(full.right() - pad_x, y), l.v(0.08), rgba(255, 255, 255, 0.18 * a)));
            y += l.v(0.4);
        }
        for e in self.hijri.next.clone() {
            let (m, r1) = self.text.mesh(&ctx, Pos2::new(x, y + rh / 2.0), Vec2::new(0.0, 0.5), &format!("{} · ", e.en), &row, fade(Color32::WHITE, a));
            meshes.extend(m);
            let (m, _) = self.text.mesh(&ctx, Pos2::new(r1.right(), y + rh / 2.0), Vec2::new(0.0, 0.5), &e.ar, &row_ar, fade(Color32::WHITE, a));
            meshes.extend(m);
            let days = if e.left > 0 { format!("{}d", e.left) } else { "today".into() };
            let (m, _) = self.text.mesh(&ctx, Pos2::new(full.right() - pad_x, y + rh / 2.0), Vec2::new(1.0, 0.5), &days, &row_days, rgb_a(GOLD, a));
            meshes.extend(m);
            y += rh;
        }
        y += l.v(0.3);
        let (m, _) = self.text.mesh(&ctx, Pos2::new(x, y), Vec2::ZERO, "Expected dates · moon sighting may shift them", &small, rgba(255, 255, 255, 0.45 * a));
        meshes.extend(m);
        for mut m in meshes {
            gfx::transform_mesh(&mut m, &tf);
            p.add(m);
        }
    }

    fn draw_title(&mut self, p: &Painter, l: &L, r: f32) {
        if r > 0.02 {
            return;
        }
        let Some(m) = self.current_mosque().cloned() else { return };
        let k = bezier(0.0, 0.0, 0.58, 1.0, prog(self.time, self.enter_start, 0.0, 0.9));
        let a = k;
        let dx = lerp(-l.v(3.0), 0.0, k);
        let name = m.name.to_uppercase();
        let ns = Style::new(Font::Inter, l.v(3.0), 700).lh(1.3);
        let ps = Style::new(Font::Inter, l.v(1.8), 400).lh(1.3);
        // Both sit on one baseline, the line box's bottom at 14.9vw.
        let baseline = l.bottom(14.9) - 0.285 * l.v(3.0);
        let x = l.left(19.6) + dx;
        let shadow = Vec2::new(0.0, l.v(0.2));
        let npos = Pos2::new(x, baseline + 0.285 * l.v(3.0));
        let nb = self.text.draw(p, npos + shadow, Vec2::new(0.0, 1.0), &name, &ns, rgba(0, 0, 0, 0.4 * a));
        self.text.draw(p, npos, Vec2::new(0.0, 1.0), &name, &ns, fade(Color32::WHITE, a));
        let px = nb.right() + l.v(1.2);
        let max_w = l.left(19.6 + 72.0) - px;
        if max_w > l.v(4.0) {
            let place = m.place.clone();
            let pos = Pos2::new(px, baseline + 0.285 * l.v(1.8));
            let clip = p.with_clip_rect(Rect::from_min_max(Pos2::new(px, l.win.top()), Pos2::new(px + max_w, l.win.bottom())));
            self.text.draw(&clip, pos + shadow, Vec2::new(0.0, 1.0), &place, &ps, rgba(0, 0, 0, 0.35 * a));
            self.text.draw(&clip, pos, Vec2::new(0.0, 1.0), &place, &ps, fade(Color32::WHITE, 0.85 * a));
        }
    }

    fn prayer_rects(&self, l: &L, r: f32) -> (Rect, Rect) {
        let nw = lerp(14.0, 8.6, r);
        let nh = lerp(14.0, 7.6, r);
        let ph = lerp(9.4, 5.4, r);
        let bottom = l.bottom(5.0);
        let nx = Rect::from_min_max(Pos2::new(l.left(4.0), bottom - l.v(nh)), Pos2::new(l.left(4.0 + nw), bottom));
        let panel = Rect::from_min_max(Pos2::new(nx.right() + l.v(1.2), bottom - l.v(ph)), Pos2::new(l.right(4.0), bottom));
        (nx, panel)
    }

    fn draw_prayers(&mut self, p: &Painter, l: &L, r: f32) {
        let t = self.time;
        let (lat, lng) = (CITIES[self.cfg.city].1, CITIES[self.cfg.city].2);
        let times = prayer::prayer_times(self.now.date_naive(), lat, lng);
        let next = self.cards_next;
        let (nx, panel) = self.prayer_rects(l, r);
        let enter_start = self.enter_start;
        let enter = |delay: f64| bezier(0.2, 0.8, 0.3, 1.2, prog(t, enter_start, delay, 0.7));
        let ctx = p.ctx().clone();

        // ---- The other four, starting with the one after the next prayer, in one panel.
        {
            let k = enter(0.15);
            let a = prog(t, enter_start, 0.15, 0.35);
            let dy = lerp(l.v(3.0), 0.0, k);
            let sc = lerp(0.92, 1.0, k);
            let c = panel.center();
            let sh = self.buddy.shake(crate::buddy::Target::Panel, t) * l.u;
            let tf = move |q: Pos2| c + (q - c) * sc + Vec2::new(sh.x, dy + sh.y);
            let rad = l.v(lerp(2.2, 1.6, r));
            let mut meshes = self.glass(l, panel, rad, 0.0, false, a, Some((rgba(20, 34, 62, 0.5), rgba(6, 11, 24, 0.66))));
            meshes.extend(outline_mesh(&gfx::rounded_points(panel, rad), 1.0, rgba(255, 255, 255, 0.14 * a)));
            let cw = panel.width() / 4.0;
            let small = Style::new(Font::Inter, l.v(lerp(1.3, 0.9, r)), 700).lh(1.2).spacing(0.18);
            let small_ar = Style::new(Font::Cairo, l.v(lerp(1.3, 0.9, r)), 700).lh(1.2);
            let big = Style::new(Font::Inter, l.v(lerp(4.0, 2.1, r)), 700).lh(1.0);
            for k in 0..4 {
                let i = (next + k + 1) % 5;
                let cx = panel.left() + cw * (k as f32 + 0.5);
                if k > 0 {
                    let x = panel.left() + cw * k as f32;
                    meshes.push(line_mesh(Pos2::new(x, panel.top() + panel.height() * 0.12), Pos2::new(x, panel.bottom() - panel.height() * 0.12), 1.0, rgba(255, 255, 255, 0.16 * a)));
                }
                let past = times[i] < self.now;
                let o = if past { 0.7 } else { 1.0 } * a;
                let label = prayer::name(i, self.now.date_naive()).to_uppercase();
                let lsz = self.text.measure(&ctx, &label, &small);
                let asz = self.text.measure(&ctx, prayer::ar_name(i, self.now.date_naive()), &small_ar);
                let gap = l.v(0.8);
                let total_w = lsz.x + gap + asz.x;
                let bh = l.v(lerp(4.0, 2.1, r));
                let mt = l.v(lerp(0.5, 0.2, r));
                let block = lsz.y + mt + bh;
                let top = panel.center().y - block / 2.0;
                let (m, _) = self.text.mesh(&ctx, Pos2::new(cx - total_w / 2.0, top), Vec2::ZERO, &label, &small, rgb_a(SKY, o));
                meshes.extend(m);
                let (m, _) = self.text.mesh(&ctx, Pos2::new(cx - total_w / 2.0 + lsz.x + gap, top + lsz.y / 2.0), Vec2::new(0.0, 0.5), prayer::ar_name(i, self.now.date_naive()), &small_ar, rgb_a(SKY, o));
                meshes.extend(m);
                let hm = format!("{:02}:{:02}", times[i].hour(), times[i].minute());
                let (m, _) = self.text.mesh(&ctx, Pos2::new(cx, top + lsz.y + mt), Vec2::new(0.5, 0.0), &hm, &big, fade(Color32::WHITE, o));
                meshes.extend(m);
            }
            for mut m in meshes {
                gfx::transform_mesh(&mut m, &tf);
                p.add(m);
            }
        }

        // ---- The next prayer: a big white card.
        {
            let rad = l.v(lerp(2.6, 1.6, r));
            let k = enter(0.0);
            let a = prog(t, enter_start, 0.0, 0.35);
            let mut sx = lerp(0.92, 1.0, k);
            let mut sy = sx;
            let mut dy = lerp(l.v(3.0), 0.0, k);
            let mut rot = 0.0f32;
            match self.card_anim {
                CardAnim::Due(s) => {
                    // jump: .9 s, twice
                    let e = t - s;
                    if e < 1.8 {
                        let q = ((e % 0.9) / 0.9) as f32;
                        let keys: [(f32, f32, f32, f32, f32); 6] = [
                            (0.0, 1.0, 1.0, 0.0, 0.0),
                            (0.15, 1.12, 0.86, 0.0, 0.0),
                            (0.4, 1.0, 1.0, -4.0, -9.0),
                            (0.6, 1.0, 1.0, -3.0, 9.0),
                            (0.8, 1.1, 0.9, 0.0, 0.0),
                            (1.0, 1.0, 1.0, 0.0, 0.0),
                        ];
                        for w in keys.windows(2) {
                            if q <= w[1].0 {
                                let f = (q - w[0].0) / (w[1].0 - w[0].0);
                                let f = (1.0 - (f * std::f32::consts::PI).cos()) / 2.0;
                                sx = lerp(w[0].1, w[1].1, f);
                                sy = lerp(w[0].2, w[1].2, f);
                                dy = l.v(lerp(w[0].3, w[1].3, f));
                                rot = lerp(w[0].4, w[1].4, f).to_radians();
                                break;
                            }
                        }
                    }
                }
                CardAnim::FlipOut(s) => {
                    let q = bezier(0.42, 0.0, 1.0, 1.0, prog(t, s, 0.0, 0.5));
                    sx = (q * std::f32::consts::FRAC_PI_2).cos() * lerp(1.0, 0.8, q);
                    sy = lerp(1.0, 0.8, q);
                    dy = 0.0;
                }
                CardAnim::FlipIn(s) => {
                    let q = bezier(0.2, 1.5, 0.4, 1.0, prog(t, s, 0.0, 1.0));
                    let ang = (1.0 - q).max(0.0) * std::f32::consts::FRAC_PI_2;
                    sx = ang.cos() * lerp(0.8, 1.0, q.min(1.0));
                    sy = lerp(0.8, 1.0, q);
                    dy = 0.0;
                    if t - s > 1.0 {
                        self.card_anim = CardAnim::None;
                    }
                }
                CardAnim::None => {}
            }
            let c = nx.center();
            let sh = self.buddy.shake(crate::buddy::Target::NextCard, t) * l.u;
            let dy = dy + sh.y;
            let rot = rot + sh.x * 0.02;
            let (sin, cos) = rot.sin_cos();
            let tf = move |q: Pos2| {
                let v = q - c;
                let v = Vec2::new(v.x * sx, v.y * sy);
                c + Vec2::new(v.x * cos - v.y * sin, v.x * sin + v.y * cos) + Vec2::new(0.0, dy)
            };
            let mut meshes = vec![gfx::glow_mesh(nx, rad, l.v(2.0), Vec2::ZERO, rgba(159, 216, 255, 0.35 * a))];
            meshes.extend(self.glass(l, nx, rad, 1.0, false, a, None));
            // Shine: a light band sweeping across every 4 s.
            let cyc = ((t % 4.0) / 4.0) as f32;
            if cyc < 0.45 {
                let q = (1.0 - ((cyc / 0.45) * std::f32::consts::PI).cos()) / 2.0;
                let bw = nx.width() * 0.35;
                let x0 = nx.left() + lerp(-1.2, 3.2, q) * bw;
                let poly = gfx::rounded_points(nx, rad);
                let peak = rgba(120, 180, 255, 0.45 * a);
                let left = gfx::clip_x(&poly, x0, x0 + bw / 2.0);
                meshes.push(gfx::fan(&left, |q| gfx::lerp_color(Color32::TRANSPARENT, peak, (q.x - x0) / (bw / 2.0))));
                let right = gfx::clip_x(&poly, x0 + bw / 2.0, x0 + bw);
                meshes.push(gfx::fan(&right, |q| gfx::lerp_color(peak, Color32::TRANSPARENT, (q.x - x0 - bw / 2.0) / (bw / 2.0))));
            }
            let fs = l.v(lerp(1.5, 1.0, r));
            let lh = lerp(1.4, 1.25, r);
            let ar = Style::new(Font::Cairo, fs, 700).lh(lh);
            let en = Style::new(Font::Inter, fs, 700).lh(lh).spacing(0.12);
            let bfs = l.v(lerp(4.0, 2.5, r));
            let big = Style::new(Font::Inter, bfs, 700).lh(1.0).spacing(-0.02);
            let em_fs = l.v(lerp(1.1, 0.62, r));
            let em = Style::new(Font::Inter, em_fs, 700).lh(1.2);
            let hm = format!("{:02}:{:02}", times[next].hour(), times[next].minute());
            let (mt, mb) = (l.v(lerp(0.3, 0.1, r)), l.v(lerp(0.5, 0.1, r)));
            let h_total = fs * lh * 2.0 + mt + bfs + mb + em_fs * 1.2;
            let mut y = nx.center().y - h_total / 2.0;
            let cx = nx.center().x;
            let dark = fade(hex(DARK), a);
            let (m, _) = self.text.mesh(&ctx, Pos2::new(cx, y), Vec2::new(0.5, 0.0), prayer::ar_name(next, times[next].date_naive()), &ar, dark);
            meshes.extend(m);
            y += fs * lh;
            let (m, _) = self.text.mesh(&ctx, Pos2::new(cx, y), Vec2::new(0.5, 0.0), &prayer::name(next, times[next].date_naive()).to_uppercase(), &en, dark);
            meshes.extend(m);
            y += fs * lh + mt;
            let (m, _) = self.text.mesh(&ctx, Pos2::new(cx, y), Vec2::new(0.5, 0.0), &hm, &big, dark);
            meshes.extend(m);
            y += bfs + mb;
            let label = self.cards_label.clone();
            let (m, _) = self.text.mesh(&ctx, Pos2::new(cx, y), Vec2::new(0.5, 0.0), &label, &em, rgb_a(0x1d4ed8, a * beat(t, 2.0)));
            meshes.extend(m);
            for mut m in meshes {
                gfx::transform_mesh(&mut m, &tf);
                p.add(m);
            }
        }
    }

    fn quran_button_rect(&self, l: &L, r: f32) -> Rect {
        let s = l.v(6.0);
        let bottom = l.bottom(lerp(20.0, 14.0, r));
        let right = l.right(4.0 + 2.0 * 7.2);
        Rect::from_min_max(Pos2::new(right - s, bottom - s), Pos2::new(right, bottom))
    }

    fn draw_shortcuts(&mut self, ui: &Ui, p: &Painter, l: &L, live: bool, r: f32, ppp: f32) {
        let t = self.time;
        let s = l.v(6.0);
        let q = self.quran_button_rect(l, r);
        let ps5 = q.translate(Vec2::new(l.v(7.2), 0.0));
        let tv = ps5.translate(Vec2::new(l.v(7.2), 0.0));
        let pop = bezier(0.2, 0.8, 0.3, 1.4, prog(t, self.enter_start, 0.5, 0.6));
        let pop_a = prog(t, self.enter_start, 0.5, 0.2);

        // Mini buttons rise above the Quran button while it reads.
        let open = ui.ctx().animate_bool_with_time(egui::Id::new("minis"), self.quran.open, 0.7);
        if open > 0.001 {
            let minis: [(&str, f32, f32, f32); 4] = [("qprev", 7.2, 4.5, 0.0), ("qnext", 12.4, 4.5, 0.08), ("qclose", 17.6, 4.5, 0.16), ("qwho", 22.8, 5.6, 0.24)];
            for (id, lift, size, delay) in minis {
                let raw = ((open * 0.7 - delay) / 0.45).clamp(0.0, 1.0);
                let k = if self.quran.open { bezier(0.2, 0.9, 0.3, 1.5, raw) } else { open };
                if k <= 0.001 {
                    continue;
                }
                let a = if self.quran.open { (raw / 0.66).min(1.0) } else { open };
                let sz = l.v(size);
                let cx = if id == "qwho" { q.left() - l.v(0.05) + sz / 2.0 } else { q.center().x };
                let c = Pos2::new(cx, q.bottom() - sz / 2.0 - l.v(lift) * k);
                let sc = lerp(0.3, 1.0, k);
                let rect = Rect::from_center_size(c, Vec2::splat(sz * sc));
                let (hov, click) = self.hit(ui, id, rect, live && self.quran.open);
                if click {
                    match id {
                        "qprev" => quran::prev(self),
                        "qnext" => quran::next(self),
                        "qclose" => quran::shut(self),
                        _ => quran::next_reciter(self),
                    }
                }
                let bg = if hov { hex(CREAM) } else { rgba(10, 18, 40, 0.85) };
                p.circle_filled(c, sz * sc / 2.0, fade(bg, a));
                p.circle_stroke(c, sz * sc / 2.0, egui::Stroke::new(1.0_f32, rgba(255, 255, 255, 0.35 * a)));
                let fg = if hov { hex(0x101a40) } else { Color32::WHITE };
                if id == "qwho" {
                    let who = self.quran.who_shown;
                    let face = Rect::from_center_size(c, Vec2::splat(sz * sc));
                    self.face(p, face, who, a);
                    let bs = l.v(1.7) * sc;
                    let badge = Rect::from_min_size(face.max - Vec2::splat(bs - l.v(0.3)), Vec2::splat(bs));
                    p.circle_filled(badge.center(), bs / 2.0, rgb_a(GOLD, a));
                    self.svgs.icon(p, "mic", &icons::mic(), badge.shrink(l.v(0.25) * sc), rgb_a(0x0b1530, a), ppp);
                } else {
                    let svg = match id {
                        "qprev" => icons::prev(),
                        "qnext" => icons::next(),
                        _ => icons::close(),
                    };
                    self.svgs.icon(p, id, &svg, Rect::from_center_size(c, Vec2::splat(l.v(2.2) * sc)), fade(fg, a), ppp);
                }
            }
        }

        use crate::buddy::Target;
        let buttons: [(&str, Rect); 3] = [
            ("quran", q.translate(self.buddy.shake(Target::Quran, t) * l.u)),
            ("ps5", ps5.translate(self.buddy.shake(Target::Ps5, t) * l.u)),
            ("live", tv.translate(self.buddy.shake(Target::Live, t) * l.u)),
        ];
        for (id, rect) in buttons {
            let (hov, click) = self.hit(ui, id, rect, live);
            // No PlayStation during a rest: the button is faded and only says how long is left.
            let off = id == "ps5" && self.resting();
            let hov = hov && !off;
            let pop_a = if off { pop_a * 0.3 } else { pop_a };
            if click && off {
                let left = ((self.cfg.rest_until - self.now_ms()) as f64 / 1000.0).ceil().max(0.0) as i64;
                self.toast(format!("PlayStation rest: {:02}:{:02} to go", left / 60, left % 60));
            } else if click {
                match id {
                    "quran" => quran::button(self),
                    "ps5" => self.launch_on_tv(rect.center(), crate::tv::PS5_APP, "PS5"),
                    _ => self.launch_on_tv(rect.center(), crate::tv::LIVE_APP, "Live TV"),
                }
            }
            let sc = lerp(0.4, 1.0, pop) * if hov { 1.06 } else { 1.0 };
            let rr = Rect::from_center_size(rect.center(), Vec2::splat(s * sc));
            self.paint_glass(p, l, rr, rr.width() / 2.0, if hov { 1.0 } else { 0.0 }, true, pop_a);
            let fg = fade(if hov { hex(DARK) } else { Color32::WHITE }, pop_a);
            let icon = Rect::from_center_size(rr.center(), Vec2::splat(l.v(3.0) * sc));
            let (name, svg) = match id {
                "quran" if self.quran.playing() => ("pause", icons::pause()),
                "quran" => ("play", icons::play()),
                "ps5" => ("ps5", icons::ps5()),
                _ => ("live", icons::live()),
            };
            self.svgs.icon(p, name, &svg, icon, fg, ppp);
            if id == "quran" {
                if let Some(pc) = self.quran.loading_percent() {
                    // A thin ring shows the recitation downloading.
                    let a0 = -std::f32::consts::FRAC_PI_2;
                    let a1 = a0 + std::f32::consts::TAU * (pc.max(3) as f32 / 100.0);
                    let n = 48;
                    let pts: Vec<Pos2> = (0..=n)
                        .map(|i| {
                            let a = a0 + (a1 - a0) * i as f32 / n as f32;
                            rr.center() + Vec2::new(a.cos(), a.sin()) * (rr.width() / 2.0 - l.v(0.2))
                        })
                        .collect();
                    p.add(egui::Shape::line(pts, egui::Stroke::new(l.v(0.25), hex(GOLD))));
                }
            }
        }
    }

    /// A reciter's photo in a circle (centre top, cover), or the first letter of the name.
    fn face(&mut self, p: &Painter, rect: Rect, who: usize, a: f32) {
        match self.faces.get(who).and_then(|f| f.clone()) {
            Some(tex) => {
                let size = tex.size_vec2();
                let scale = (rect.width() / size.x).max(rect.height() / size.y);
                let s = size * scale;
                let off = Pos2::new(rect.center().x - s.x / 2.0, rect.top());
                gfx::rounded_fill(p, rect, rect.width() / 2.0, |_| fade(Color32::WHITE, a), Some((tex.id(), &|q: Pos2| Pos2::new((q.x - off.x) / s.x, (q.y - off.y) / s.y))));
            }
            None => {
                p.circle_filled(rect.center(), rect.width() / 2.0, rgb_a(0x23345f, a));
                let st = Style::new(Font::Cairo, rect.height() * 0.42, 700).lh(1.2);
                let first: String = RECITERS[who].ar.chars().next().map(String::from).unwrap_or_default();
                self.text.draw(p, rect.center(), Vec2::splat(0.5), &first, &st, rgb_a(GOLD, a));
            }
        }
    }

    fn draw_quran_card(&mut self, p: &Painter, l: &L, r: f32) {
        let open = p.ctx().animate_bool_with_time(egui::Id::new("qcard"), self.quran.open, 0.5);
        if open <= 0.001 {
            return;
        }
        let k = if self.quran.open { bezier(0.2, 0.9, 0.3, 1.3, open) } else { open };
        let a = (open / 0.8).min(1.0);
        let w = l.v(lerp(68.0, 71.0, r));
        let h = l.v(lerp(26.5, 34.0, r));
        let bottom = l.bottom(lerp(20.0, 14.0, r));
        let full = Rect::from_min_max(Pos2::new(l.left(4.0), bottom - h), Pos2::new(l.left(4.0) + w, bottom));
        let sc = lerp(0.94, 1.0, k);
        let dy = lerp(l.v(3.0), 0.0, k);
        let rect = Rect::from_center_size(full.center() + Vec2::new(0.0, dy), full.size() * sc);
        let rad = l.v(2.2) * sc;
        gfx::rounded_fill(p, rect, rad, |_| rgba(7, 14, 34, 0.84 * a), None);
        gfx::rounded_outline(p, rect, rad, 1.0, rgba(255, 231, 163, 0.4 * a));
        let inner = Rect::from_min_max(rect.min + Vec2::new(l.v(2.0), l.v(1.4)) * sc, rect.max - Vec2::new(l.v(2.0), l.v(1.4)) * sc);
        // Head: surah name, reciter, English name and aya count.
        let head_h = l.v(3.2) * sc;
        let hs = Style::new(Font::Cairo, l.v(1.6) * sc, 700).lh(1.4);
        let hs_en = Style::new(Font::Inter, l.v(1.6) * sc, 700).lh(1.4);
        let gold = rgb_a(CREAM, a);
        let hy = inner.top() + head_h / 2.0 - l.v(0.3) * sc;
        let (name, info, verse) = match &self.quran.surah {
            Some(s) => (s.name.clone(), format!("{} · {} / {}", s.english, self.quran.aya + 1, s.verses.len()), s.verses.get(self.quran.aya).cloned()),
            None => (String::new(), String::new(), None),
        };
        // The surah name is a button that opens the list (commit 3a6dc84: #qName).
        if name.is_empty() {
            self.qname_rect = None;
        } else {
            let nsz = self.text.measure(p.ctx(), &name, &hs);
            let pad = l.v(1.0) * sc;
            let pill = Rect::from_min_size(Pos2::new(inner.left(), hy - l.v(1.6) * sc * 0.75), Vec2::new(nsz.x + pad * 2.0 + l.v(1.2) * sc, l.v(1.6) * sc * 1.5));
            let hot = self.surah_list || p.ctx().pointer_hover_pos().map(|q| pill.contains(q)).unwrap_or(false);
            let rad = pill.height() / 2.0;
            gfx::rounded_fill(p, pill, rad, |_| if hot { rgb_a(GOLD, a) } else { rgba(255, 216, 107, 0.14 * a) }, None);
            gfx::rounded_outline(p, pill, rad, l.v(0.12) * sc, rgba(255, 216, 107, 0.7 * a));
            let fg = if hot { rgb_a(0x0b1530, a) } else { gold };
            self.text.draw(p, Pos2::new(pill.left() + pad, hy), Vec2::new(0.0, 0.5), &name, &hs, fg);
            // the little ▾
            let c = Pos2::new(pill.right() - pad * 0.9, hy + l.v(0.1) * sc);
            let t = l.v(0.35) * sc;
            p.add(egui::Shape::convex_polygon(vec![c + Vec2::new(-t, -t * 0.5), c + Vec2::new(t, -t * 0.5), c + Vec2::new(0.0, t * 0.6)], fg, egui::Stroke::NONE));
            self.qname_rect = if self.quran.open && a > 0.9 { Some(pill) } else { None };
        }
        self.text.draw(p, Pos2::new(inner.right(), hy), Vec2::new(1.0, 0.5), &info, &hs_en, gold);
        // Reciter in the middle: face, Arabic name · English name.
        let who_i = self.quran.who_shown;
        let who = &RECITERS[who_i];
        let ar_sz = self.text.measure(p.ctx(), who.ar, &hs);
        let en = format!(" · {}", who.en);
        let en_sz = self.text.measure(p.ctx(), &en, &hs_en);
        let fsz = l.v(3.6) * sc;
        let total = fsz + l.v(0.7) * sc + ar_sz.x + en_sz.x;
        let mut x = inner.center().x - total / 2.0;
        let face = Rect::from_center_size(Pos2::new(x + fsz / 2.0, hy), Vec2::splat(fsz));
        self.face(p, face, who_i, a);
        p.circle_stroke(face.center(), fsz / 2.0, egui::Stroke::new(l.v(0.15) * sc, rgb_a(GOLD, a)));
        x += fsz + l.v(0.7) * sc;
        self.text.draw(p, Pos2::new(x, hy), Vec2::new(0.0, 0.5), who.ar, &hs, gold);
        self.text.draw(p, Pos2::new(x + ar_sz.x, hy), Vec2::new(0.0, 0.5), &en, &hs_en, gold);
        let line_y = inner.top() + head_h;
        p.line_segment([Pos2::new(inner.left(), line_y), Pos2::new(inner.right(), line_y)], egui::Stroke::new(1.0_f32, rgba(255, 255, 255, 0.18 * a)));
        // Photo credit or download note, bottom right.
        let note = match self.quran.loading_percent() {
            Some(pc) if pc < 100 && self.quran.surah.is_some() => format!("Loading the recitation… {pc}%"),
            _ if who.pic.is_some() => format!("Photo: {}", who.by),
            _ => String::new(),
        };
        if !note.is_empty() {
            self.text.draw(p, Pos2::new(rect.right() - l.v(1.6) * sc, rect.bottom() - l.v(0.4) * sc), Vec2::new(1.0, 1.0), &note, &Style::new(Font::Inter, l.v(0.65) * sc, 400), rgba(255, 255, 255, 0.4 * a));
        }
        // The aya, word by word, right to left.
        let body = Rect::from_min_max(Pos2::new(inner.left(), line_y + l.v(0.8) * sc), Pos2::new(inner.right(), inner.bottom()));
        let Some(words) = verse else {
            self.text.draw(p, body.center(), Vec2::splat(0.5), "…", &Style::new(Font::Inter, l.v(4.3), 700), fade(Color32::WHITE, a));
            return;
        };
        let whole = self.quran.sources.get(self.quran.source).and_then(|src| src.times.get(self.quran.aya)).map(|t| t.words.is_empty()).unwrap_or(false);
        let mut tokens = words.clone();
        tokens.push(format!("﴿{}﴾", prayer::arabic_digits(self.quran.aya as i64 + 1)));
        let n = words.join(" ").chars().count();
        // A long aya gets smaller until all of it fits the card (2.5 is the smallest readable).
        let mut step = if n < 90 { 5.4_f32 } else if n < 220 { 4.3 } else if n < 500 { 3.3 } else { 2.5 };
        loop {
        let fs = l.v(step) * sc;
        let st = Style::new(Font::Cairo, fs, 700).lh(1.6);
        let line_h = fs * 2.0;
        let gap = fs * 0.28;
        let pad = fs * 0.08;
        let sizes: Vec<Vec2> = tokens.iter().map(|w| self.text.measure(p.ctx(), w, &st)).collect();
        // Lines that fit, filled right to left.
        let mut lines: Vec<Vec<usize>> = vec![Vec::new()];
        let mut lw = 0.0;
        for (i, s) in sizes.iter().enumerate() {
            let first = lines.last().unwrap().is_empty();
            let need = s.x + 2.0 * pad + if first { 0.0 } else { gap };
            if lw + need > body.width() && !first {
                lines.push(Vec::new());
                lw = s.x + 2.0 * pad;
            } else {
                lw += need;
            }
            lines.last_mut().unwrap().push(i);
        }
        let total_h = lines.len() as f32 * line_h;
        if total_h > body.height() && step > 2.5 {
            step = (step - 0.25).max(2.5);
            continue;
        }
        let mut boxes: Vec<Rect> = vec![Rect::NOTHING; tokens.len()];
        let top0 = if total_h <= body.height() { body.center().y - total_h / 2.0 } else { body.top() };
        for (li, line) in lines.iter().enumerate() {
            let width: f32 = line.iter().map(|&i| sizes[i].x + 2.0 * pad).sum::<f32>() + gap * line.len().saturating_sub(1) as f32;
            let mut x = body.center().x + width / 2.0;
            let cy = top0 + li as f32 * line_h + line_h / 2.0;
            for &i in line {
                let w = sizes[i].x + 2.0 * pad;
                boxes[i] = Rect::from_min_max(Pos2::new(x - w, cy - line_h / 2.0), Pos2::new(x, cy + line_h / 2.0));
                x -= w + gap;
            }
        }
        // Still too long: keep the recited line in view. Without word timings, move down with the
        // time gone by in the aya, so the last lines show before it ends.
        let word = self.quran.word;
        let target = if total_h <= body.height() {
            0.0
        } else if word >= 0 && (word as usize) < boxes.len() {
            (boxes[word as usize].top() - body.top() - body.height() / 3.0).clamp(0.0, total_h - body.height())
        } else if whole && self.quran.ready {
            let done = self.quran.sources.get(self.quran.source).and_then(|src| src.times.get(self.quran.aya))
                .map(|t| ((self.quran.player.pos_ms() - t.from) / (t.to - t.from).max(1.0)).clamp(0.0, 1.0) as f32)
                .unwrap_or(0.0);
            (done * total_h - body.height() / 2.0).clamp(0.0, total_h - body.height())
        } else {
            0.0
        };
        self.quran.scroll += (target - self.quran.scroll) * 0.12;
        let sy = self.quran.scroll;
        let clip = p.with_clip_rect(body.expand(l.v(0.3)).intersect(p.clip_rect()));
        // The gold highlight glides to the recited word.
        if word >= 0 && (word as usize) < words.len() {
            let b = boxes[word as usize].translate(Vec2::new(0.0, -sy));
            let hb = Rect::from_center_size(b.center(), Vec2::new(b.width(), fs * 1.6));
            let id = egui::Id::new("glide");
            let ctx = p.ctx();
            let x0 = ctx.animate_value_with_time(id.with("x0"), hb.left(), 0.12);
            let x1 = ctx.animate_value_with_time(id.with("x1"), hb.right(), 0.12);
            let y0 = ctx.animate_value_with_time(id.with("y0"), hb.top(), 0.12);
            let y1 = ctx.animate_value_with_time(id.with("y1"), hb.bottom(), 0.12);
            clip.rect_filled(Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1)), fs * 0.25, rgb_a(GOLD, a));
        }
        for (i, tok) in tokens.iter().enumerate() {
            let b = boxes[i].translate(Vec2::new(0.0, -sy));
            let color = if whole && i < words.len() {
                hex(0xffd86b) // no word timings: the whole aya in gold
            } else if i < words.len() && (i as i32) == word {
                hex(0x0b1530)
            } else if i < words.len() && (i as i32) < word {
                hex(0xffe9b0)
            } else {
                Color32::WHITE
            };
            self.text.draw(&clip, b.center(), Vec2::splat(0.5), tok, &st, fade(color, a));
        }
        break;
        }
    }

    /// The surah list (commit 3a6dc84, #surahs): the last places first, then all 114 surahs.
    fn draw_surahs(&mut self, ui: &Ui, p: &Painter, l: &L, live: bool) {
        let win = l.win;
        let block = ui.interact(win, ui.id().with("surah-block"), Sense::click());
        let _ = block;
        p.rect_filled(win, 0.0, rgba(5, 10, 28, 0.96));
        let title = Style::new(Font::Inter, l.v(2.0), 600).lh(1.3);
        let r = self.text.draw(p, Pos2::new(l.left(4.0), l.top(1.6)), Vec2::ZERO, "Surahs · ", &title, hex(GOLD));
        self.text.draw(p, Pos2::new(r.right(), r.center().y), Vec2::new(0.0, 0.5), "السور", &Style::new(Font::Cairo, l.v(2.0), 700).lh(1.3), hex(GOLD));
        let mut chosen: Option<(usize, usize)> = None;
        let button = |app: &mut App, id: String, rect: Rect, here: bool, border: bool| -> (bool, bool) {
            let (hov, click) = app.hit(ui, &id, rect, live);
            let fill = if hov { hex(GOLD) } else { rgba(255, 255, 255, 0.09) };
            gfx::rounded_fill(p, rect, l.v(1.0), |_| fill, None);
            if border || here {
                gfx::rounded_outline(p, rect, l.v(1.0), l.v(if here { 0.16 } else { 0.12 }), hex(GOLD));
            }
            (hov, click)
        };
        // Close.
        let close = Rect::from_min_size(Pos2::new(l.right(4.0) - l.v(3.4), l.top(1.4)), Vec2::splat(l.v(3.4)));
        let (hov, click) = button(self, "sclose".into(), close, false, false);
        let xs = l.v(0.7);
        let xc = if hov { hex(0x0b1530) } else { Color32::WHITE };
        p.line_segment([close.center() - Vec2::splat(xs), close.center() + Vec2::splat(xs)], egui::Stroke::new(l.v(0.2), xc));
        p.line_segment([close.center() + Vec2::new(xs, -xs), close.center() + Vec2::new(-xs, xs)], egui::Stroke::new(l.v(0.2), xc));
        if click {
            self.surah_list = false;
            return;
        }
        // The last places.
        let ms = Style::new(Font::Inter, l.v(1.35), 600).lh(1.2);
        let mut x = l.left(4.0);
        for (k, (n, i)) in crate::quran::marks(self).into_iter().enumerate() {
            let Some(s) = self.surah_names.get(n.wrapping_sub(1)) else { continue };
            let label = format!("▶ {} · aya {}", s.1, i + 1);
            let label = label.replace('▶', "");
            let sz = self.text.measure(p.ctx(), &label, &ms);
            let rect = Rect::from_min_size(Pos2::new(x, l.top(5.4)), Vec2::new(sz.x + l.v(2.8) + l.v(1.2), l.v(1.35) * 1.2 + l.v(1.6)));
            if rect.right() > l.right(4.0) {
                break;
            }
            let (hov, click) = button(self, format!("mark{k}"), rect, false, true);
            let fg = if hov { hex(0x0b1530) } else { Color32::WHITE };
            let c = Pos2::new(rect.left() + l.v(1.4) + l.v(0.35), rect.center().y);
            let t = l.v(0.45);
            p.add(egui::Shape::convex_polygon(vec![c + Vec2::new(-t * 0.6, -t), c + Vec2::new(t, 0.0), c + Vec2::new(-t * 0.6, t)], fg, egui::Stroke::NONE));
            self.text.draw(p, Pos2::new(rect.left() + l.v(1.4) + l.v(1.2), rect.center().y), Vec2::new(0.0, 0.5), &label, &ms, fg);
            if click {
                chosen = Some((n, i));
            }
            x = rect.right() + l.v(1.0);
        }
        // All 114, six to a row, scrolling.
        let area = Rect::from_min_max(Pos2::new(l.left(3.6), l.top(10.4)), Pos2::new(l.left(3.6 + 93.0), win.bottom() - l.v(1.2)));
        let cell = Vec2::new(l.v(14.4), l.v(6.4));
        let step = cell + Vec2::splat(l.v(0.8));
        let cols = 6usize;
        let rows = (self.surah_names.len() + cols - 1) / cols;
        let max_scroll = (rows as f32 * step.y - area.height()).max(0.0);
        let now = self.quran.surah.as_ref().map(|s| s.number).unwrap_or(self.cfg.position().0);
        if self.list_scroll < 0.0 {
            let row = ((now.max(1) - 1) / cols) as f32;
            self.list_scroll = (row * step.y - area.height() / 3.0).clamp(0.0, max_scroll);
        }
        let wheel = ui.input(|i| i.smooth_scroll_delta.y);
        self.list_scroll = (self.list_scroll - wheel).clamp(0.0, max_scroll);
        let clip = p.with_clip_rect(area.intersect(p.clip_rect()));
        let ar = Style::new(Font::Cairo, l.v(1.9), 700).lh(1.35);
        let en = Style::new(Font::Inter, l.v(1.05), 400).lh(1.5);
        for (k, s) in self.surah_names.clone().iter().enumerate() {
            let (row, col) = (k / cols, k % cols);
            let rect = Rect::from_min_size(area.min + Vec2::new(col as f32 * step.x + l.v(0.4), row as f32 * step.y + l.v(0.4) - self.list_scroll), cell);
            if rect.bottom() < area.top() || rect.top() > area.bottom() {
                continue;
            }
            let visible = area.contains(rect.center());
            let (hov, click) = {
                let (hov, click) = if visible { self.hit(ui, &format!("s{k}"), rect.intersect(area), live) } else { (false, false) };
                let fill = if hov { hex(GOLD) } else { rgba(255, 255, 255, 0.09) };
                gfx::rounded_fill(&clip, rect, l.v(1.0), |_| fill, None);
                if k + 1 == now {
                    gfx::rounded_outline(&clip, rect, l.v(1.0), l.v(0.16), hex(GOLD));
                }
                (hov, click)
            };
            let fg = if hov { hex(0x0b1530) } else { Color32::WHITE };
            self.text.draw(&clip, Pos2::new(rect.right() - l.v(0.8), rect.top() + l.v(0.5)), Vec2::new(1.0, 0.0), &s.0, &ar, fg);
            self.text.draw(&clip, Pos2::new(rect.left() + l.v(0.8), rect.bottom() - l.v(0.5)), Vec2::new(0.0, 1.0), &format!("{} · {}", k + 1, s.1), &en, fg);
            if click {
                chosen = Some((k + 1, 0));
            }
        }
        if let Some((n, i)) = chosen {
            crate::quran::choose(self, n, i);
        }
    }

    fn draw_footer(&mut self, p: &Painter, l: &L) {
        let h = l.v(1.8);
        let bottom = l.bottom(1.4);
        let cy = bottom - h / 2.0;
        let op = 0.65;
        let st = Style::new(Font::Inter, l.v(0.85), 400).lh(1.2);
        let bold = Style::new(Font::Inter, l.v(0.85), 700).lh(1.2);
        let copy = format!("© {} trtdigital.ma", self.now.year());
        let r1 = self.text.draw(p, Pos2::new(l.left(4.6), cy), Vec2::new(0.0, 0.5), &copy, &st, rgba(255, 255, 255, 0.7 * op));
        let sep_x = r1.right() + l.v(1.2);
        p.line_segment([Pos2::new(sep_x, cy - l.v(0.6)), Pos2::new(sep_x, cy + l.v(0.6))], egui::Stroke::new(1.0_f32, rgba(255, 255, 255, 0.4 * op)));
        let credit = self.current_mosque().map(|m| format!("Photo: {} · {}", m.by, m.license)).unwrap_or_default();
        let cr = self.text.draw(p, Pos2::new(l.right(4.6), cy), Vec2::new(1.0, 0.5), &credit, &st, rgba(255, 255, 255, 0.3 * op));
        // News ticker: 110 s per loop, starting 35 s in.
        let news = Rect::from_min_max(Pos2::new(sep_x + l.v(1.2), bottom - h), Pos2::new(cr.left() - l.v(1.2), bottom));
        if news.width() <= 0.0 {
            return;
        }
        let items = [
            ("trtdigital.ma", "Google Premier Partner 2026 agency in Casablanca: SEO, SEA, GEO, social ads, websites and e-commerce"),
            ("sea.ma", "Google Ads and paid campaigns: Google, Meta, TikTok, Snap, Amazon and Microsoft Ads"),
            ("trtmaroc.com", "SEO and digital marketing in Casablanca, with guides on AEO/GEO, web and social media"),
        ];
        let mut widths = Vec::new();
        let mut total = 0.0;
        for (b, s) in items {
            let wb = self.text.measure(p.ctx(), b, &bold).x;
            let ws = self.text.measure(p.ctx(), s, &st).x;
            widths.push((wb, ws));
            total += wb + l.v(0.6) + ws + l.v(4.0);
        }
        let span = news.width() + total;
        let phase = (((self.time + 35.0) % 110.0) / 110.0) as f32;
        let mut x = news.left() + news.width() - phase * span;
        let clip = p.with_clip_rect(news);
        for ((b, s), (wb, ws)) in items.iter().zip(widths) {
            self.text.draw(&clip, Pos2::new(x, cy), Vec2::new(0.0, 0.5), b, &bold, fade(hex(SKY), op));
            x += wb + l.v(0.6);
            self.text.draw(&clip, Pos2::new(x, cy), Vec2::new(0.0, 0.5), s, &st, rgba(255, 255, 255, 0.75 * op));
            x += ws + l.v(4.0);
        }
    }

    fn draw_effects(&mut self, p: &Painter, l: &L) {
        let t = self.time;
        let (nx, _) = self.prayer_rects(l, if self.quran.open { 1.0 } else { 0.0 });
        let colours = [hex(CREAM), hex(SKY), Color32::WHITE, hex(0xffb3c7)];
        for b in &self.bursts {
            let c = if b.center.x.is_nan() { nx.center() } else { b.center };
            let q = bezier(0.1, 0.7, 0.3, 1.0, prog(t, b.start, 0.0, 1.2));
            let o = 1.0 - bezier(0.42, 0.0, 1.0, 1.0, prog(t, b.start, 0.0, 1.2));
            for i in 0..18 {
                let angle = i as f32 / 18.0 * std::f32::consts::TAU;
                let far = l.w * (0.09 + (i % 3) as f32 * 0.035);
                let pos = c + Vec2::new(angle.cos(), angle.sin()) * far * q;
                gfx::star(p, pos, l.v(1.6), if i % 2 == 1 { 5 } else { 4 }, q * std::f32::consts::TAU, fade(colours[i % 4], o));
            }
        }
        for w in &self.waves {
            let q = bezier(0.4, 0.0, 0.2, 1.0, prog(t, w.start, 0.0, 0.65));
            let o = 1.0 - prog(t, w.start, 1.8, 0.4);
            p.circle_filled(w.center, l.v(3.0) * lerp(1.0, 40.0, q), fade(hex(0x0b1a2e), o));
        }
    }

    fn draw_cities(&mut self, ui: &Ui, p: &Painter, l: &L, live: bool) {
        let w = l.v(22.0);
        let pad = l.v(1.2);
        let hs = Style::new(Font::Inter, l.v(1.2), 700).lh(1.25);
        let bs = Style::new(Font::Inter, l.v(1.2), 400).lh(1.25);
        let row_h = l.v(1.2) * 1.25 + l.v(1.2);
        let h = pad * 2.0 + l.v(1.5) + l.v(0.6) + row_h * CITIES.len() as f32;
        let rect = Rect::from_min_size(Pos2::new(l.x0 + l.w * 0.39, l.top(7.5)), Vec2::new(w, h));
        p.rect_filled(rect, l.v(1.4), rgba(10, 16, 24, 0.95));
        self.text.draw(p, rect.min + Vec2::splat(pad), Vec2::ZERO, "City (prayer times and weather)", &hs, Color32::WHITE);
        let mut y = rect.top() + pad + l.v(1.5) + l.v(0.6);
        let mut chosen = None;
        for (n, c) in CITIES.iter().enumerate() {
            let b = Rect::from_min_size(Pos2::new(rect.left() + pad, y), Vec2::new(w - 2.0 * pad, row_h));
            let (hov, click) = self.hit(ui, &format!("city{n}"), b, live);
            if click {
                chosen = Some(n);
            }
            if hov {
                p.rect_filled(b, l.v(1.0), Color32::WHITE);
            }
            let label = if n == self.cfg.city { format!("{} ✓", c.0) } else { c.0.to_string() };
            self.text.draw(p, Pos2::new(b.left() + l.v(1.0), b.center().y), Vec2::new(0.0, 0.5), &label, &bs, if hov { hex(DARK) } else { Color32::WHITE });
            y += row_h;
        }
        if let Some(n) = chosen {
            self.set_city(n);
            self.city_open = false;
        } else if live && ui.input(|i| i.pointer.primary_clicked()) {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                let date_zone = Rect::from_center_size(Pos2::new(l.cx(), l.top(5.6)), Vec2::new(l.v(30.0), l.v(2.2)));
                if !rect.contains(pos) && !date_zone.contains(pos) {
                    self.city_open = false;
                }
            }
        }
    }

    fn draw_toast(&mut self, p: &Painter, l: &L) {
        let Some((text, at)) = self.toast.clone() else { return };
        let e = self.time - at;
        let a = if e < 0.3 {
            e / 0.3
        } else if e < crate::app::TOAST_SECONDS {
            1.0
        } else {
            1.0 - (e - crate::app::TOAST_SECONDS) / 0.3
        } as f32;
        let a = a.clamp(0.0, 1.0);
        let st = Style::new(Font::Inter, l.v(1.2), 400).lh(1.3).wrap(l.w * 0.4 - l.v(1.6), HAlign::Center);
        let sz = self.text.measure(p.ctx(), &text, &st);
        let rect = Rect::from_min_size(Pos2::new(l.x0 + l.w * 0.3, l.top(8.0)), Vec2::new(l.w * 0.4, sz.y + l.v(1.6)));
        let rad = l.v(4.0).min(rect.height() / 2.0);
        gfx::rounded_fill(p, rect, rad, |_| rgba(10, 16, 24, 0.55 * a), None);
        gfx::rounded_fill(p, rect, rad, |_| rgba(255, 255, 255, 0.1 * a), None);
        gfx::rounded_outline(p, rect, rad, 1.0, rgba(255, 255, 255, 0.28 * a));
        self.text.draw(p, rect.center(), Vec2::splat(0.5), &text, &st, fade(Color32::WHITE, a));
    }

    /// The PS5 rest is only a timer: the rest of the app keeps working (index.html #rest).
    fn draw_rest(&mut self, p: &Painter, l: &L, r: f32) {
        let r = r.clamp(0.0, 1.0);
        let left = ((self.cfg.rest_until - self.now_ms()) as f64 / 1000.0).ceil().max(0.0) as i64;
        let gold = hex(0xffe7a3);
        // Large under the date; beside the crescent while the Quran is open.
        let x = lerp(l.cx(), l.left(11.0), r);
        let ax = lerp(0.5, 0.0, r);
        let label = Style::new(Font::Inter, l.v(lerp(1.5, 1.0, r)), 700).lh(1.2);
        let top = self.text.draw(p, Pos2::new(x, l.top(lerp(9.0, 2.8, r))), Vec2::new(ax, 0.0), "PlayStation rest · take a break", &label, gold);
        let big = Style::new(Font::Inter, l.v(lerp(7.0, 2.8, r)), 300).lh(1.1);
        self.text.draw(p, Pos2::new(x, top.bottom()), Vec2::new(ax, 0.0), &format!("{:02}:{:02}", left / 60, left % 60), &big, gold);
    }

    fn draw_intro(&mut self, ui: &Ui, p: &Painter, l: &L) {
        let Some(intro) = &self.intro else { return };
        let (start, aya, item) = (intro.start, intro.aya, intro.item.clone());
        let t = self.time;
        let win = l.win;
        let a = prog(t, start, 0.0, 0.7);
        gfx::gradient(p, win, &[(0.0, fade(hex(0x050b1f), a)), (1.0, fade(hex(0x1b2257), a))], true);
        let rise = |delay: f64| {
            let k = bezier(0.2, 0.8, 0.3, 1.0, prog(t, start + 0.06, delay, 0.9));
            (prog(t, start + 0.06, delay, 0.9), lerp(l.v(2.5), 0.0, k))
        };
        let kind = if aya { "آية اليوم · Today's Aya" } else { "دعاء اليوم · Today's Dua" };
        let n = item.ar.chars().count();
        let ar_fs = l.v(if n < 90 { 4.0 } else if n < 180 { 3.1 } else if n < 300 { 2.4 } else { 1.9 });
        let en_len = item.en.chars().count();
        let en_fs = l.v(if en_len < 160 { 1.6 } else if en_len < 320 { 1.35 } else { 1.15 });
        let ks = Style::new(Font::Cairo, l.v(1.8), 700).lh(1.4).ltr();
        let ars = Style::new(Font::Cairo, ar_fs, 700).lh(1.9).wrap(l.v(80.0), HAlign::Center);
        let ens = Style::new(Font::Inter, en_fs, 400).lh(1.5).wrap(l.v(66.0), HAlign::Center);
        let refs = Style::new(Font::Inter, l.v(1.1), 400).lh(1.3);
        let reference = format!("{} · {} {}", item.surah, item.name, item.reference);
        let ctx = p.ctx().clone();
        let ksz = self.text.measure(&ctx, kind, &ks);
        let asz = self.text.measure(&ctx, &item.ar, &ars);
        let esz = self.text.measure(&ctx, &item.en, &ens);
        let rsz = self.text.measure(&ctx, &reference, &refs);
        let foot_h = l.v(4.0);
        let total = ksz.y + l.v(2.0) + asz.y + l.v(2.0) + esz.y + l.v(1.0) + rsz.y + l.v(2.6) + foot_h;
        let mut y = win.center().y - total / 2.0;
        let cx = l.cx();
        let (o, dy) = rise(0.0);
        self.text.draw(p, Pos2::new(cx, y + dy), Vec2::new(0.5, 0.0), kind, &ks, rgb_a(CREAM, o));
        y += ksz.y + l.v(2.0);
        let (o, dy) = rise(0.35);
        self.text.draw(p, Pos2::new(cx, y + dy), Vec2::new(0.5, 0.0), &item.ar, &ars, fade(Color32::WHITE, o));
        y += asz.y + l.v(2.0);
        let (o, dy) = rise(0.8);
        self.text.draw(p, Pos2::new(cx, y + dy), Vec2::new(0.5, 0.0), &item.en, &ens, fade(Color32::WHITE, 0.85 * o));
        y += esz.y + l.v(1.0);
        let (o, dy) = rise(1.1);
        self.text.draw(p, Pos2::new(cx, y + dy), Vec2::new(0.5, 0.0), &reference, &refs, rgb_a(0x9fc3ff, o));
        y += rsz.y + l.v(2.6);
        let (o, dy) = rise(1.3);
        let left = (crate::app::INTRO_SECONDS - (t - start)).ceil().max(0.0) as i64;
        let ss = Style::new(Font::Inter, l.v(1.3), 600).lh(1.2);
        let skip_sz = self.text.measure(&ctx, "Skip", &ss) + Vec2::new(l.v(5.2), l.v(2.0));
        let row_w = l.v(4.0) + l.v(1.6) + skip_sz.x;
        let c1 = Pos2::new(cx - row_w / 2.0 + l.v(2.0), y + foot_h / 2.0 + dy);
        p.circle_stroke(c1, l.v(2.0) - l.v(0.1), egui::Stroke::new(l.v(0.2), rgb_a(CREAM, o)));
        self.text.draw(p, c1, Vec2::splat(0.5), &left.to_string(), &Style::new(Font::Inter, l.v(1.6), 700).lh(1.2), fade(Color32::WHITE, o));
        let skip = Rect::from_min_size(Pos2::new(cx - row_w / 2.0 + l.v(5.6), y + foot_h / 2.0 - skip_sz.y / 2.0 + dy), skip_sz);
        // Clicks elsewhere do nothing underneath.
        let _ = ui.interact(win, ui.id().with("intro-block"), Sense::click());
        let (hov, click) = self.hit(ui, "skip", skip, true);
        p.rect_filled(skip.expand(l.v(0.3)), l.v(3.3), rgba(255, 255, 255, if hov { 0.9 } else { 0.7 } * o));
        p.rect_filled(skip, l.v(3.0), rgb_a(CREAM, o));
        self.text.draw(p, skip.center(), Vec2::splat(0.5), "Skip", &ss, rgb_a(DARK, o));
        // The bar at the bottom empties over 15 s.
        let rest = (1.0 - (t - start - 0.06) / crate::app::INTRO_SECONDS).clamp(0.0, 1.0) as f32;
        p.rect_filled(Rect::from_min_size(Pos2::new(win.left(), win.bottom() - l.v(0.5)), Vec2::new(win.width() * rest, l.v(0.5))), 0.0, rgb_a(CREAM, a));
        if click {
            self.hide_intro();
        }
    }

    fn draw_adhan(&mut self, ui: &Ui, p: &Painter, l: &L, ppp: f32) {
        let Some(ad) = &self.adhan else { return };
        let (name, time_s, since) = (ad.name, ad.time.clone(), ad.since);
        let t = self.time;
        let win = l.win;
        let block = ui.interact(win, ui.id().with("adhan-block"), Sense::click());
        gfx::gradient(p, win, &[(0.0, hex(0x050a1f)), (0.6, hex(0x14245a)), (1.0, hex(0x3b3470))], true);
        // Stars at the TV page's places, twinkling.
        for i in 0..36 {
            let left = ((i * 37 + 7) % 100) as f32 / 100.0;
            let top = ((i * 53 + 5) % 60) as f32 / 100.0;
            let delay = (i % 9) as f64 * 0.4;
            let q = (((t + 2.6 * 4.0 - delay) % 2.6) / 2.6) as f32;
            let s = (1.0 - (q * std::f32::consts::TAU).cos()) / 2.0;
            let o = 1.0 - 0.75 * s;
            let sc = 1.0 - 0.4 * s;
            let c = Pos2::new(win.left() + win.width() * left + l.v(0.15), win.top() + win.height() * top + l.v(0.15));
            p.circle_filled(c, l.v(0.15) * sc, fade(Color32::WHITE, o));
        }
        // The moon, floating.
        let fl = ((1.0 - ((t % 6.0) / 6.0 * std::f64::consts::TAU).cos()) / 2.0) as f32;
        let moon = Rect::from_min_size(Pos2::new(l.right(4.0) - l.v(6.0), win.top() + l.v(3.0) - l.v(1.0) * fl), Vec2::splat(l.v(6.0)));
        // The drawing spans 140 units from (-40, -30), the disc being 100 units (6vw).
        let mrect = Rect::from_min_size(moon.min - Vec2::new(l.v(2.4), l.v(1.8)), Vec2::splat(l.v(8.4)));
        self.svgs.icon(p, "moon", &icons::moon(), mrect, Color32::WHITE, ppp);
        // Drifting clouds.
        for (top, dur, delay) in [(10.0, 45.0, 0.0), (36.0, 60.0, -20.0), (44.0, 36.0, -9.0)] {
            let q = (((t - delay) % dur) / dur) as f32;
            let x = l.left(-30.0) + l.v(135.0) * q;
            let y = l.top(top);
            let c = rgba(255, 255, 255, 0.13);
            p.rect_filled(Rect::from_min_size(Pos2::new(x, y), Vec2::new(l.v(24.0), l.v(6.0))), l.v(3.0), c);
            p.circle_filled(Pos2::new(x + l.v(8.5), y + l.v(6.0 - 1.5 - 4.5)), l.v(4.5), c);
            p.circle_filled(Pos2::new(x + l.v(14.5), y + l.v(6.0 - 1.5 - 3.5)), l.v(3.5), c);
        }
        // The north-pole map: night side, sun and the city.
        let earth = Rect::from_min_size(Pos2::new(l.left(3.5), l.top(11.0)), Vec2::splat(l.v(33.0)));
        let svg = self.earth().to_string();
        if let Some(id) = self.svgs.get(p.ctx(), "earth", &svg, (earth.width() * ppp) as u32, (earth.height() * ppp) as u32 + (self.earth_minute % 2) as u32) {
            p.image(id, earth, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        let (_, lat, lng) = self.city();
        let (hx, hy) = prayer::on_map(lat, lng);
        let hc = earth.center() + Vec2::new(hx as f32, hy as f32) / 2020.0 * earth.width();
        let hr = 22.0 / 2020.0 * earth.width();
        let b = beat(t, 1.6);
        p.circle_filled(hc, hr + 3.5 / 2020.0 * earth.width(), fade(Color32::WHITE, b));
        p.circle_filled(hc, hr, fade(hex(0xd8402b), b));

        // The call, to the right of the map.
        let k = bezier(0.2, 0.9, 0.3, 1.3, prog(t, since, 0.0, 0.9));
        let a = prog(t, since, 0.0, 0.4);
        let dy = lerp(l.v(3.0), 0.0, k);
        let cx = l.left(38.0 + 31.0);
        let mut y = win.top() + l.v(4.5) + dy;
        let h2 = Style::new(Font::Cairo, l.v(2.8), 700).lh(1.6);
        let h2e = Style::new(Font::Inter, l.v(2.8), 700).lh(1.6);
        let ar = format!("حان وقت صلاة {}", prayer::ar_name(name, self.now.date_naive()));
        let r = self.text.draw(p, Pos2::new(cx, y), Vec2::new(0.5, 0.0), &ar, &h2, fade(Color32::WHITE, a));
        y = r.bottom();
        let r = self.text.draw(p, Pos2::new(cx, y), Vec2::new(0.5, 0.0), &format!("Time for {}", prayer::name(name, self.now.date_naive())), &h2e, fade(Color32::WHITE, a));
        y = r.bottom();
        let r = self.text.draw(p, Pos2::new(cx, y), Vec2::new(0.5, 0.0), &time_s, &Style::new(Font::Inter, l.v(8.5), 300).lh(1.1), fade(Color32::WHITE, a));
        y = r.bottom() + l.v(0.6);
        let dua = "اللَّهُمَّ رَبَّ هَذِهِ الدَّعْوَةِ التَّامَّةِ، وَالصَّلَاةِ الْقَائِمَةِ، آتِ مُحَمَّدًا الْوَسِيلَةَ وَالْفَضِيلَةَ، وَابْعَثْهُ مَقَامًا مَحْمُودًا الَّذِي وَعَدْتَهُ";
        let r = self.text.draw(p, Pos2::new(cx, y), Vec2::new(0.5, 0.0), dua, &Style::new(Font::Cairo, l.v(2.1), 400).lh(1.9).wrap(l.v(55.0), HAlign::Center), fade(Color32::WHITE, a));
        y = r.bottom() + l.v(1.4);
        // "Make wudu and go to pray", beating.
        let gs = Style::new(Font::Cairo, l.v(1.8), 700).lh(1.6);
        let ge = Style::new(Font::Inter, l.v(1.8), 700).lh(1.6);
        let g1 = "هيّا توضّأ وقُم إلى الصلاة";
        let g2 = "Make wudu and go to pray";
        let s1 = self.text.measure(p.ctx(), g1, &gs);
        let s2 = self.text.measure(p.ctx(), g2, &ge);
        let gw = s1.x.max(s2.x) + l.v(5.2);
        let gh = s1.y + s2.y + l.v(1.4);
        let pill = Rect::from_min_size(Pos2::new(cx - gw / 2.0, y), Vec2::new(gw, gh));
        let bo = beat(t, 2.0) * a;
        p.rect_filled(pill, l.v(4.0).min(gh / 2.0), rgb_a(CREAM, bo));
        self.text.draw(p, Pos2::new(cx, pill.top() + l.v(0.7)), Vec2::new(0.5, 0.0), g1, &gs, rgb_a(0x101a40, bo));
        self.text.draw(p, Pos2::new(cx, pill.top() + l.v(0.7) + s1.y), Vec2::new(0.5, 0.0), g2, &ge, rgb_a(0x101a40, bo));
        y = pill.bottom() + l.v(1.2);
        self.text.draw(p, Pos2::new(cx, y), Vec2::new(0.5, 0.0), "Press Esc or click to close", &Style::new(Font::Inter, l.v(1.5), 400).lh(1.3), rgba(255, 255, 255, 0.7 * a));
        if block.clicked() && t - since > 0.8 {
            self.stop_adhan();
        }
    }
}
