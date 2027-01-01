//! A little friend for the children: a round fellow with curly hair and a beard but no eyes or
//! mouth. While the Quran is off he pops in from a side of the screen and runs to press play,
//! but he can't see: he slips, tumbles and bonks into the cards and the other buttons, gets dizzy
//! and wanders off. Click him and he hears you: he goes straight to the button and presses play.

use crate::app::L;
use crate::gfx::{self, hex, rgba};
use egui::epaint::Mesh;
use egui::{Color32, Painter, Pos2, Rect, Vec2};

/// Things he can bump into; they shake when he does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Target {
    Quran,
    Ps5,
    Live,
    NextCard,
    Panel,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Peek,
    Run,
    Slip,
    Lie,
    GetUp,
    Tumble,
    Bonk,
    Dizzy,
    Hear,
    Tap,
    Cheer,
}

#[derive(Clone, Copy, Debug)]
enum Event {
    None,
    Shake(Target),
    Press,
}

/// Positions are in the stage's "vw": x from the stage's left, y up from the window's bottom.
#[derive(Clone, Copy, Debug)]
struct Step {
    kind: Kind,
    from: Vec2,
    to: Vec2,
    dur: f64,
    event: Event,
}

pub struct Buddy {
    steps: Vec<Step>,
    start: f64,
    /// When he next comes out (seconds on the app clock).
    next_visit: f64,
    fired: usize,
    helped: bool,
    shake: Option<(Target, f64)>,
    bursts: Vec<(Vec2, f64)>,
    /// Set when he presses play; the app opens the Quran.
    pub pressed: bool,
}

const SIZE: f32 = 6.4; // vw, feet to hair
const RUN: f32 = 16.0; // vw per second
const FIRST_VISIT: f64 = 6.0;

// Where things are on the home screen (vw), from the TV page's layout.
const QURAN: Vec2 = Vec2::new(78.6, 23.0);
const PS5: Vec2 = Vec2::new(85.8, 23.0);
const LIVE: Vec2 = Vec2::new(93.0, 23.0);

fn ease(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

impl Buddy {
    pub fn new() -> Buddy {
        Buddy { steps: Vec::new(), start: 0.0, next_visit: FIRST_VISIT, fired: 0, helped: false, shake: None, bursts: Vec::new(), pressed: false }
    }

    pub fn active(&self) -> bool {
        !self.steps.is_empty()
    }

    fn total(&self) -> f64 {
        self.steps.iter().map(|s| s.dur).sum()
    }

    /// Bring him out now (for a preview).
    pub fn call(&mut self, now: f64, height_vw: f32) {
        self.plan(now, height_vw);
    }

    /// Off the screen at once (an overlay opened).
    pub fn hide(&mut self, now: f64) {
        if self.active() {
            self.steps.clear();
            self.next_visit = now + 20.0 + fastrand::f64() * 30.0;
        }
    }

    fn step(kind: Kind, from: Vec2, to: Vec2, dur: f64) -> Step {
        Step { kind, from, to, dur, event: Event::None }
    }

    fn run(from: Vec2, to: Vec2) -> Step {
        let d = (to - from).length();
        Self::step(Kind::Run, from, to, (d / RUN).max(0.25) as f64)
    }

    /// A new visit: in from a side, a mishap on the way, a bump into the wrong thing, off again.
    fn plan(&mut self, now: f64, height_vw: f32) {
        self.steps.clear();
        self.fired = 0;
        self.helped = false;
        self.start = now;
        let top = (height_vw - 8.0).max(30.0);
        let side = fastrand::u8(0..3);
        let (outside, peek) = match side {
            0 => {
                let y = 30.0 + fastrand::f32() * (top - 30.0).max(1.0);
                (Vec2::new(-6.0, y), Vec2::new(2.5, y))
            }
            1 => {
                let y = 30.0 + fastrand::f32() * (top - 30.0).max(1.0);
                (Vec2::new(106.0, y), Vec2::new(97.5, y))
            }
            _ => {
                let x = if fastrand::bool() { 18.0 + fastrand::f32() * 14.0 } else { 66.0 + fastrand::f32() * 12.0 };
                (Vec2::new(x, height_vw + 6.0), Vec2::new(x, height_vw - 6.5))
            }
        };
        let mut s = vec![Self::step(Kind::Peek, outside, peek, 1.1)];
        let mut at = peek;
        // A first mishap halfway to the button.
        let mid = at + (QURAN + Vec2::new(0.0, 6.0) - at) * (0.35 + fastrand::f32() * 0.2);
        match fastrand::u8(0..3) {
            0 => {
                s.push(Self::run(at, mid));
                let slide = mid + (mid - at).normalized() * 5.0;
                s.push(Self::step(Kind::Slip, mid, slide, 0.7));
                s.push(Self::step(Kind::Lie, slide, slide, 0.7));
                s.push(Self::step(Kind::GetUp, slide, slide, 0.45));
                at = slide;
            }
            1 => {
                s.push(Self::run(at, mid));
                let roll = mid + (mid - at).normalized() * 7.0;
                s.push(Self::step(Kind::Tumble, mid, roll, 0.9));
                s.push(Self::step(Kind::Dizzy, roll, roll, 0.9));
                at = roll;
            }
            _ => {
                // Down onto the prayer panel's top edge: bonk.
                let hit = Vec2::new((mid.x).clamp(24.0, 70.0), 14.9);
                s.push(Self::run(at, hit));
                let back = hit + Vec2::new(0.0, 3.0);
                s.push(Step { kind: Kind::Bonk, from: hit, to: back, dur: 0.5, event: Event::Shake(Target::Panel) });
                s.push(Self::step(Kind::Dizzy, back, back, 1.3));
                at = back;
            }
        }
        // Then for the button... and into the wrong one.
        let (target, spot, push) = match fastrand::u8(0..3) {
            0 => (Target::Ps5, PS5, Vec2::new(0.0, -3.9)),
            1 => (Target::Live, LIVE, Vec2::new(0.0, -3.9)),
            _ => (Target::NextCard, Vec2::new(11.0, 19.0), Vec2::new(0.0, 0.5)),
        };
        let hit = spot + push;
        s.push(Self::run(at, hit));
        let back = hit + (hit - spot).normalized() * 3.0 + Vec2::new(if hit.x < 50.0 { 2.0 } else { -2.0 }, 0.0);
        s.push(Step { kind: Kind::Bonk, from: hit, to: back, dur: 0.5, event: Event::Shake(target) });
        s.push(Self::step(Kind::Dizzy, back, back, 1.6));
        // Off through the nearest side.
        let exit = if back.x < 50.0 { Vec2::new(-7.0, back.y + 4.0) } else { Vec2::new(107.0, back.y + 4.0) };
        s.push(Self::run(back, exit));
        self.steps = s;
    }

    /// Clicked: he hears it, runs straight under the Quran button and presses play.
    fn help(&mut self, now: f64, at: Vec2) {
        self.helped = true;
        self.start = now;
        self.fired = 0;
        let under = QURAN + Vec2::new(0.0, -4.6);
        let exit = if at.x < 50.0 { Vec2::new(-7.0, under.y + 2.0) } else { Vec2::new(107.0, under.y + 2.0) };
        self.steps = vec![
            Self::step(Kind::Hear, at, at, 0.8),
            Self::run(at, under),
            Step { kind: Kind::Tap, from: under, to: under, dur: 0.7, event: Event::Press },
            Self::step(Kind::Cheer, under, under, 1.2),
            Self::run(under, exit),
        ];
    }

    /// The shake offset of a target he bumped into.
    pub fn shake(&self, target: Target, now: f64) -> Vec2 {
        match self.shake {
            Some((t, s)) if t == target && now - s < 0.6 => {
                let e = (now - s) as f32;
                let k = (1.0 - e / 0.6).max(0.0);
                Vec2::new((e * 55.0).sin() * 0.7 * k, (e * 40.0).cos().abs() * -0.4 * k)
            }
            _ => Vec2::ZERO,
        }
    }

    /// Where he is now: (step, progress 0..1, index).
    fn current(&self, now: f64) -> Option<(Step, f32, usize)> {
        let mut t = now - self.start;
        for (i, s) in self.steps.iter().enumerate() {
            if t < s.dur {
                return Some((*s, (t / s.dur) as f32, i));
            }
            t -= s.dur;
        }
        None
    }

    /// Call every frame.
    pub fn update(&mut self, now: f64, overlay: bool, quran_open: bool, enabled: bool, height_vw: f32) {
        self.bursts.retain(|b| now - b.1 < 0.8);
        // After he pressed play himself he may finish cheering while the Quran opens.
        let keep = quran_open && self.helped && !overlay;
        if !enabled || overlay || (quran_open && !keep) {
            self.hide(now);
            if self.next_visit < now + 8.0 {
                self.next_visit = now + 8.0;
            }
            return;
        }
        if !self.active() {
            if now >= self.next_visit {
                self.plan(now, height_vw);
            }
            return;
        }
        // Fire each step's event once, when it starts.
        while self.fired < self.steps.len() {
            let begin: f64 = self.start + self.steps[..self.fired].iter().map(|s| s.dur).sum::<f64>();
            if now < begin {
                break;
            }
            let st = self.steps[self.fired];
            match st.event {
                Event::Shake(t) => {
                    self.shake = Some((t, now));
                    self.bursts.push((st.from + Vec2::new(0.0, SIZE * 0.8), now));
                }
                Event::Press => {
                    self.shake = Some((Target::Quran, now + 0.3));
                }
                Event::None => {}
            }
            self.fired += 1;
        }
        if let Some((st, p, _)) = self.current(now) {
            if let Event::Press = st.event {
                if p > 0.45 && !self.pressed {
                    self.pressed = true;
                }
            }
        }
        if now - self.start > self.total() {
            self.steps.clear();
            self.next_visit = now + 35.0 + fastrand::f64() * 55.0;
        }
    }

    /// Draws him; returns his box so a click can reach him.
    pub fn draw(&mut self, ui: &egui::Ui, p: &Painter, l: &L, now: f64, live: bool) {
        let to_screen = |v: Vec2| Pos2::new(l.left(v.x), l.bottom(v.y));
        for (at, s) in &self.bursts {
            let q = ((now - s) / 0.8) as f32;
            let c = to_screen(*at);
            for i in 0..6 {
                let a = i as f32 / 6.0 * std::f32::consts::TAU;
                gfx::star(p, c + Vec2::new(a.cos(), a.sin()) * l.v(1.5 + 2.5 * q), l.v(1.1), 4, q * 3.0, gfx::fade(hex(0xffe7a3), 1.0 - q));
            }
        }
        let Some((st, t, idx)) = self.current(now) else { return };
        let e = ease(t);
        let mut pos = st.from + (st.to - st.from) * if st.kind == Kind::Run { t } else { e };
        let dir = {
            // face where he's going (the beard is on his front)
            let mut k = idx;
            let mut dx;
            loop {
                let s = self.steps[k];
                dx = s.to.x - s.from.x;
                if dx.abs() > 0.1 || k == 0 {
                    break;
                }
                k -= 1;
            }
            if dx < 0.0 { -1.0 } else { 1.0 }
        };
        let mut angle = 0.0f32;
        let mut stride = 0.0f32;
        let mut arms_up = false;
        let mut legs_up = false;
        let mut dizzy = false;
        let mut hear = false;
        let time = now as f32;
        match st.kind {
            Kind::Peek => {
                pos.y += (t * std::f32::consts::PI * 3.0).sin().abs() * 0.8;
                angle = (t * 14.0).sin() * 0.15;
            }
            Kind::Run => {
                stride = (time * 16.0).sin();
                pos.y += (time * 32.0).sin().abs() * 0.35;
            }
            Kind::Slip => {
                angle = -e * 1.6 * dir;
                legs_up = true;
                stride = 0.8;
            }
            Kind::Lie => {
                angle = -1.6 * dir;
                legs_up = true;
                stride = (time * 20.0).sin() * 0.6;
            }
            Kind::GetUp => {
                angle = -1.6 * dir * (1.0 - e);
            }
            Kind::Tumble => {
                angle = e * std::f32::consts::TAU * 2.0 * dir;
                pos.y += (t * std::f32::consts::PI).sin() * 1.5;
            }
            Kind::Bonk => {
                angle = -0.35 * dir * (1.0 - t);
                pos.y += (t * std::f32::consts::PI).sin() * 1.2;
                legs_up = t < 0.5;
            }
            Kind::Dizzy => {
                angle = (time * 7.0).sin() * 0.18;
                dizzy = true;
            }
            Kind::Hear => {
                angle = (time * 10.0).sin() * 0.08;
                hear = true;
                pos.y += (t * std::f32::consts::PI * 2.0).sin().abs() * 0.5;
            }
            Kind::Tap => {
                pos.y += (t * std::f32::consts::PI).sin() * 3.2;
                arms_up = true;
            }
            Kind::Cheer => {
                pos.y += (t * std::f32::consts::PI * 3.0).sin().abs() * 1.8;
                arms_up = true;
            }
        }
        let feet = to_screen(pos);
        let s = l.v(SIZE);
        let centre = feet + Vec2::new(0.0, -0.5 * s);
        let (sin, cos) = angle.sin_cos();
        let tf = move |q: Pos2| {
            // q is in his own frame (facing right, feet at 0,0, y down, units of his height)
            let v = Vec2::new(q.x * dir * s, q.y * s) - Vec2::new(0.0, -0.5 * s);
            centre + Vec2::new(v.x * cos - v.y * sin, v.x * sin + v.y * cos)
        };

        // Shadow on the ground (not turned).
        let shadow_a = if matches!(st.kind, Kind::Tap | Kind::Cheer | Kind::Tumble) { 0.12 } else { 0.22 };
        p.add(ellipse(to_screen(Vec2::new(pos.x, st.from.y + (st.to.y - st.from.y) * e)), 0.3 * s, 0.07 * s, rgba(0, 0, 0, shadow_a)));

        let ink = hex(0x2a1d14);
        let skin = hex(0xf2c79b);
        let robe = hex(0xfbf8f0);
        let hair = hex(0x3b2718);
        let beard = hex(0x4a2f1f);
        let shoe = hex(0x3a3f55);
        let mut parts: Vec<Mesh> = Vec::new();
        let o = 0.035; // outline width
        // Legs and feet.
        for side in [-1.0f32, 1.0] {
            let hip = Pos2::new(0.11 * side, -0.27);
            let swing = stride * side * 0.14;
            let foot = if legs_up { Pos2::new(0.11 * side + 0.18 + swing, -0.2) } else { Pos2::new(0.11 * side + swing, -0.03) };
            parts.push(capsule(hip, foot, 0.1 + o, ink));
            parts.push(capsule(hip, foot, 0.1, hex(0x5b4636)));
            parts.push(ellipse(foot + Vec2::new(0.04, 0.0), 0.09, 0.05, shoe));
        }
        // Arms behind the body on the far side first.
        let arm = |side: f32, parts: &mut Vec<Mesh>| {
            let shoulder = Pos2::new(0.2 * side, -0.62);
            let hand = if arms_up {
                Pos2::new(0.3 * side, -1.02)
            } else if hear {
                Pos2::new(0.2 * side + 0.05, -0.88)
            } else if dizzy {
                Pos2::new(0.36 * side, -0.5 + (time * 7.0 + side).sin() * 0.06)
            } else {
                Pos2::new(0.3 * side - stride * side * 0.12, -0.42)
            };
            parts.push(capsule(shoulder, hand, 0.09 + o, ink));
            parts.push(capsule(shoulder, hand, 0.09, robe));
            parts.push(ellipse(hand, 0.055 + o / 2.0, 0.055 + o / 2.0, ink));
            parts.push(ellipse(hand, 0.055, 0.055, skin));
        };
        arm(-1.0, &mut parts);
        // Body: a round head-and-body in one, the lower part a white robe.
        let body = Rect::from_min_max(Pos2::new(-0.27, -1.0), Pos2::new(0.27, -0.24));
        parts.push(gfx::rounded_mesh(body.expand(o), 0.27 + o, |_| ink, None));
        parts.push(gfx::rounded_mesh(body, 0.27, |_| skin, None));
        let robe_rect = Rect::from_min_max(Pos2::new(-0.27, -0.62), Pos2::new(0.27, -0.24));
        parts.push(robe_mesh(robe_rect, robe));
        parts.push(capsule(Pos2::new(-0.2, -0.36), Pos2::new(0.2, -0.36), 0.03, hex(0xd9d2c2)));
        // Curly hair on top.
        for (x, y, r) in [(-0.16, -0.95, 0.075), (-0.06, -1.01, 0.085), (0.06, -1.01, 0.085), (0.16, -0.95, 0.075), (0.22, -0.86, 0.06)] {
            parts.push(ellipse(Pos2::new(x, y), r + o / 2.0, r + o / 2.0, ink));
            parts.push(ellipse(Pos2::new(x, y), r, r, hair));
        }
        // A round beard on his front; no eyes, no mouth.
        parts.push(ellipse(Pos2::new(0.13, -0.6), 0.17 + o / 2.0, 0.13 + o / 2.0, ink));
        parts.push(ellipse(Pos2::new(0.13, -0.6), 0.17, 0.13, beard));
        for (x, y) in [(0.03, -0.5), (0.13, -0.47), (0.23, -0.51)] {
            parts.push(ellipse(Pos2::new(x, y), 0.06, 0.06, beard));
        }
        parts.push(capsule(Pos2::new(0.245, -0.88), Pos2::new(0.245, -0.64), 0.055, beard));
        arm(1.0, &mut parts);
        for mut m in parts {
            gfx::transform_mesh(&mut m, &tf);
            p.add(m);
        }
        // Dizzy stars above his head; sound waves when he hears you.
        let head = tf(Pos2::new(0.0, -1.12));
        if dizzy {
            for i in 0..3 {
                let a = time * 5.0 + i as f32 * std::f32::consts::TAU / 3.0;
                gfx::star(p, head + Vec2::new(a.cos() * 0.35 * s, a.sin() * 0.1 * s), 0.2 * s, if i % 2 == 0 { 5 } else { 4 }, a, hex(0xffd86b));
            }
        }
        if hear {
            let ear = tf(Pos2::new(-0.3, -0.8));
            for k in 0..3 {
                let r = (0.12 + 0.1 * k as f32) * s;
                let a0 = std::f32::consts::PI * 0.75;
                let pts: Vec<Pos2> = (0..=10).map(|i| {
                    let a = a0 + (i as f32 / 10.0) * std::f32::consts::FRAC_PI_2;
                    ear + Vec2::new(a.cos() * dir, a.sin()) * r
                }).collect();
                p.add(egui::Shape::line(pts, egui::Stroke::new(0.035 * s, rgba(255, 231, 163, 1.0 - 0.25 * k as f32))));
            }
        }
        // Children can click him to help.
        if live && !self.helped {
            let hit = Rect::from_center_size(centre, Vec2::new(0.8 * s, 1.15 * s));
            let r = ui.interact(hit, ui.id().with("buddy"), egui::Sense::click());
            if r.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if r.clicked() {
                self.help(now, pos);
            }
        }
    }
}

fn ellipse(c: Pos2, rx: f32, ry: f32, color: Color32) -> Mesh {
    let mut m = Mesh::default();
    m.colored_vertex(c, color);
    let n = 24u32;
    for i in 0..n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        m.colored_vertex(c + Vec2::new(a.cos() * rx, a.sin() * ry), color);
    }
    for i in 0..n {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    m
}

fn capsule(a: Pos2, b: Pos2, width: f32, color: Color32) -> Mesh {
    let mut m = Mesh::default();
    let d = (b - a).normalized();
    let d = if d.x.is_nan() { Vec2::X } else { d };
    let n = Vec2::new(-d.y, d.x) * width / 2.0;
    m.colored_vertex(a + n, color);
    m.colored_vertex(b + n, color);
    m.colored_vertex(b - n, color);
    m.colored_vertex(a - n, color);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    m.append(ellipse(a, width / 2.0, width / 2.0, color));
    m.append(ellipse(b, width / 2.0, width / 2.0, color));
    m
}

/// The lower part of the round body (a robe): the body's bottom corners, square at the top.
fn robe_mesh(r: Rect, color: Color32) -> Mesh {
    let rad = r.width() / 2.0;
    let mut pts = vec![r.left_top(), r.right_top()];
    let c = Pos2::new(r.center().x, r.bottom() - rad);
    for i in 0..=12 {
        let a = i as f32 / 12.0 * std::f32::consts::PI;
        pts.push(c + Vec2::new(a.cos() * rad, a.sin() * rad));
    }
    gfx::fan(&pts, |_| color)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_visit_ends_and_a_click_presses_play() {
        for _ in 0..50 {
            let mut b = Buddy::new();
            b.update(6.5, false, false, true, 56.25);
            assert!(b.active());
            let end = 6.5 + b.total() + 0.1;
            let mut t = 6.5;
            while t < end {
                b.update(t, false, false, true, 56.25);
                t += 0.05;
            }
            b.update(end + 0.1, false, false, true, 56.25);
            assert!(!b.active(), "the visit ends");
            assert!(!b.pressed, "alone, he never manages to press play");
        }
        let mut b = Buddy::new();
        b.call(0.0, 56.25);
        b.help(1.0, Vec2::new(40.0, 30.0));
        let mut t = 1.0;
        let mut saw = false;
        let end = 1.0 + b.total();
        while t < end {
            b.update(t, false, saw, true, 56.25);
            saw |= b.pressed;
            t += 0.05;
        }
        assert!(saw, "helped, he presses play");
    }
}
