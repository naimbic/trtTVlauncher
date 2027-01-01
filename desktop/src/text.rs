//! Text drawing with real shaping (Arabic joins and right-to-left order) through cosmic-text.
//! Each string is rasterised once into a white mask texture and tinted when drawn.

use cosmic_text::{Align, Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, Weight, Wrap};
use egui::{Color32, ColorImage, Pos2, Rect, TextureHandle, TextureOptions, Vec2};
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Font {
    /// Inter, the Latin face of the TV app.
    Inter,
    /// Cairo, the Arabic face of the TV app.
    Cairo,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum HAlign {
    Left,
    Center,
    Right,
}

/// How a string should look.
#[derive(Clone, Copy, Debug)]
pub struct Style {
    pub font: Font,
    /// Size in points (the painter's units).
    pub size: f32,
    pub weight: u16,
    /// Line height as a multiple of the size.
    pub line_height: f32,
    /// Letter spacing in em.
    pub spacing: f32,
    /// Wrap width in points, if any.
    pub wrap: Option<f32>,
    pub align: HAlign,
    /// Right-to-left paragraph (the TV page's `.ar` elements); Latin lines stay left-to-right
    /// even when they start with Arabic.
    pub rtl: bool,
}

impl Style {
    pub fn new(font: Font, size: f32, weight: u16) -> Self {
        Style { font, size, weight, line_height: 1.25, spacing: 0.0, wrap: None, align: HAlign::Left, rtl: font == Font::Cairo }
    }
    pub fn lh(mut self, lh: f32) -> Self {
        self.line_height = lh;
        self
    }
    pub fn ltr(mut self) -> Self {
        self.rtl = false;
        self
    }
    pub fn spacing(mut self, em: f32) -> Self {
        self.spacing = em;
        self
    }
    pub fn wrap(mut self, w: f32, align: HAlign) -> Self {
        self.wrap = Some(w);
        self.align = align;
        self
    }
}

#[derive(PartialEq, Eq, Hash, Clone)]
struct Key {
    text: String,
    font: Font,
    size: u32,
    weight: u16,
    lh: u32,
    spacing: i32,
    wrap: u32,
    align: HAlign,
    rtl: bool,
}

struct Entry {
    tex: Option<TextureHandle>,
    /// Size in physical pixels.
    px: Vec2,
    last: u64,
}

pub struct TextEngine {
    fs: FontSystem,
    cache: SwashCache,
    entries: HashMap<Key, Entry>,
    frame: u64,
    pub ppp: f32,
}

impl TextEngine {
    pub fn new(font_dir: &Path) -> Self {
        let mut db = cosmic_text::fontdb::Database::new();
        for name in ["inter-300", "inter-400", "inter-600", "inter-700", "cairo-ar-400", "cairo-ar-700"] {
            let _ = db.load_font_file(font_dir.join(format!("{name}.ttf")));
        }
        // System fonts only as a fallback for symbols the two faces don't have.
        db.load_system_fonts();
        let fs = FontSystem::new_with_locale_and_db("en-US".into(), db);
        TextEngine { fs, cache: SwashCache::new(), entries: HashMap::new(), frame: 0, ppp: 1.0 }
    }

    /// Call once per frame: drops strings that haven't been drawn for a while.
    pub fn begin_frame(&mut self, ppp: f32) {
        if (ppp - self.ppp).abs() > 0.001 {
            self.entries.clear();
            self.ppp = ppp;
        }
        self.frame += 1;
        let frame = self.frame;
        if frame % 60 == 0 {
            self.entries.retain(|_, e| frame - e.last < 240);
        }
    }

    fn family(font: Font) -> Family<'static> {
        match font {
            Font::Inter => Family::Name("Inter"),
            Font::Cairo => Family::Name("Cairo"),
        }
    }

    fn key(&self, text: &str, s: &Style) -> Key {
        Key {
            text: text.to_string(),
            font: s.font,
            size: (s.size * self.ppp * 4.0).round() as u32,
            weight: s.weight,
            lh: (s.line_height * 100.0) as u32,
            spacing: (s.spacing * 1000.0) as i32,
            wrap: s.wrap.map(|w| (w * self.ppp).round() as u32).unwrap_or(0),
            align: s.align,
            rtl: s.rtl,
        }
    }

    fn entry(&mut self, ctx: &egui::Context, text: &str, s: &Style) -> (Option<TextureHandle>, Vec2) {
        let key = self.key(text, s);
        let frame = self.frame;
        if let Some(e) = self.entries.get_mut(&key) {
            e.last = frame;
            return (e.tex.clone(), e.px);
        }
        let size_px = (key.size as f32 / 4.0).max(1.0);
        let line_px = size_px * s.line_height;
        let mut buffer = Buffer::new(&mut self.fs, Metrics::new(size_px, line_px));
        let wrap_px = if key.wrap > 0 { Some(key.wrap as f32) } else { None };
        buffer.set_wrap(if wrap_px.is_some() { Wrap::WordOrGlyph } else { Wrap::None });
        buffer.set_size(wrap_px, None);
        let mut attrs = Attrs::new().family(Self::family(s.font)).weight(Weight(s.weight));
        if s.spacing != 0.0 {
            attrs = attrs.letter_spacing(s.spacing);
        }
        let align = match s.align {
            HAlign::Left => Align::Left,
            HAlign::Center => Align::Center,
            HAlign::Right => Align::Right,
        };
        // A right-to-left mark first: cosmic-text drops digits that open an Arabic line.
        let arabic = |c: char| ('\u{0600}'..='\u{06FF}').contains(&c) || ('\u{FB50}'..='\u{FEFF}').contains(&c);
        let marked;
        let shaped: &str = if s.rtl {
            marked = format!("\u{200F}{text}");
            &marked
        } else if text.chars().any(arabic) {
            marked = format!("\u{200E}{text}");
            &marked
        } else {
            text
        };
        buffer.set_text(shaped, &attrs, Shaping::Advanced, if wrap_px.is_some() { Some(align) } else { None });
        buffer.shape_until_scroll(&mut self.fs, false);
        let mut h: f32 = 0.0;
        let mut min_x: f32 = f32::MAX;
        let mut max_x: f32 = 0.0;
        for run in buffer.layout_runs() {
            for g in run.glyphs.iter() {
                min_x = min_x.min(g.x);
                max_x = max_x.max(g.x + g.w);
            }
            h = run.line_top + run.line_height;
        }
        if min_x == f32::MAX {
            min_x = 0.0;
        }
        let mut w = (max_x - min_x).max(0.0);
        if let Some(ww) = wrap_px {
            w = ww;
            min_x = 0.0;
        }
        let pw = (w.ceil() as usize).max(1) + 2;
        let ph = (h.ceil() as usize).max(1) + 2;
        let mut alpha = vec![0u8; pw * ph];
        let ox = -min_x.floor() as i32 + 1;
        buffer.draw(&mut self.fs, &mut self.cache, Color::rgb(255, 255, 255), |x, y, gw, gh, c| {
            let a = c.a();
            if a == 0 {
                return;
            }
            for yy in y..y + gh as i32 {
                for xx in x + ox..x + ox + gw as i32 {
                    if xx >= 0 && yy + 1 >= 0 && (xx as usize) < pw && ((yy + 1) as usize) < ph {
                        let i = (yy + 1) as usize * pw + xx as usize;
                        alpha[i] = alpha[i].max(a);
                    }
                }
            }
        });
        let px = Vec2::new(pw as f32, ph as f32);
        let tex = if text.trim().is_empty() {
            None
        } else {
            let mut pixels = Vec::with_capacity(pw * ph);
            for a in alpha {
                pixels.push(Color32::from_rgba_premultiplied(a, a, a, a));
            }
            let img = ColorImage { size: [pw, ph], pixels };
            Some(ctx.load_texture("text", img, TextureOptions::LINEAR))
        };
        self.entries.insert(key, Entry { tex: tex.clone(), px, last: frame });
        (tex, px)
    }

    /// Size of the text box in points.
    pub fn measure(&mut self, ctx: &egui::Context, text: &str, s: &Style) -> Vec2 {
        let (_, px) = self.entry(ctx, text, s);
        px / self.ppp
    }

    /// Draws the text with its box's anchor (given by `anchor`, 0..1 in each axis) at `pos`.
    /// Returns the box.
    pub fn draw(
        &mut self,
        painter: &egui::Painter,
        pos: Pos2,
        anchor: Vec2,
        text: &str,
        s: &Style,
        color: Color32,
    ) -> Rect {
        let (mesh, rect) = self.mesh(painter.ctx(), pos, anchor, text, s, color);
        if let Some(m) = mesh {
            painter.add(m);
        }
        rect
    }

    /// Like `draw`, but returns the textured quad so it can be moved or turned first.
    pub fn mesh(
        &mut self,
        ctx: &egui::Context,
        pos: Pos2,
        anchor: Vec2,
        text: &str,
        s: &Style,
        color: Color32,
    ) -> (Option<egui::epaint::Mesh>, Rect) {
        let (tex, px) = self.entry(ctx, text, s);
        let size = px / self.ppp;
        let min = pos - Vec2::new(size.x * anchor.x, size.y * anchor.y);
        // Snap to whole pixels so the glyphs stay sharp.
        let min = Pos2::new((min.x * self.ppp).round() / self.ppp, (min.y * self.ppp).round() / self.ppp);
        let rect = Rect::from_min_size(min, size);
        let mesh = tex.filter(|_| color.a() > 0).map(|tex| {
            let mut m = egui::epaint::Mesh::with_texture(tex.id());
            m.add_rect_with_uv(rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), color);
            m
        });
        (mesh, rect)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hijri_line_shapes() {
        let dir = crate::assets::asset_dir().join("fonts");
        let mut db = cosmic_text::fontdb::Database::new();
        for name in ["cairo-ar-400", "inter-400"] {
            db.load_font_file(dir.join(format!("{name}.ttf"))).unwrap();
        }
        let mut fs = FontSystem::new_with_locale_and_db("en-US".into(), db);
        let mut b = Buffer::new(&mut fs, Metrics::new(40.0, 60.0));
        b.set_wrap(Wrap::None);
        b.set_size(None, None);
        let text = "\u{200F}٢٢ رجب ١٤٤٨ هـ";
        b.set_text(text, &Attrs::new().family(Family::Name("Cairo")), Shaping::Advanced, None);
        b.shape_until_scroll(&mut fs, false);
        for run in b.layout_runs() {
            println!("run rtl={} w={} top={}", run.rtl, run.line_w, run.line_top);
            for g in run.glyphs {
                println!("  {:?} x={} w={} id={}", &text[g.start..g.end], g.x, g.w, g.glyph_id);
            }
        }
    }
}
