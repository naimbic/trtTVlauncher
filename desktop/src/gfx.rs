//! Drawing helpers: gradients, rounded shapes with per-point colour or texture (the frosted
//! glass cards), SVG icons rendered with resvg, stars and sparkles.

use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::{Color32, ColorImage, Painter, Pos2, Rect, TextureHandle, TextureId, TextureOptions, Vec2};
use std::collections::HashMap;

/// A colour with transparency, blended the way a browser does (premultiplied in sRGB space;
/// egui's own from_rgba_unmultiplied premultiplies in linear space, which looks much lighter).
pub fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color32 {
    let a = a.clamp(0.0, 1.0);
    let m = |c: u8| (c as f32 * a).round() as u8;
    Color32::from_rgba_premultiplied(m(r), m(g), m(b), (a * 255.0).round() as u8)
}

pub fn hex(h: u32) -> Color32 {
    Color32::from_rgb((h >> 16) as u8, (h >> 8) as u8, h as u8)
}

pub fn fade(c: Color32, a: f32) -> Color32 {
    c.gamma_multiply(a.clamp(0.0, 1.0))
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let [ar, ag, ab, aa] = a.to_array();
    let [br, bg, bb, ba] = b.to_array();
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(m(ar, br), m(ag, bg), m(ab, bb), m(aa, ba))
}

/// Colour at `t` along a list of (position 0..1, colour) stops.
pub fn stops_at(stops: &[(f32, Color32)], t: f32) -> Color32 {
    if t <= stops[0].0 {
        return stops[0].1;
    }
    for w in stops.windows(2) {
        if t <= w[1].0 {
            let span = (w[1].0 - w[0].0).max(1e-6);
            return lerp_color(w[0].1, w[1].1, (t - w[0].0) / span);
        }
    }
    stops[stops.len() - 1].1
}

/// A top-to-bottom (vertical = true) or left-to-right gradient over a rectangle.
pub fn gradient(painter: &Painter, rect: Rect, stops: &[(f32, Color32)], vertical: bool) {
    let mut mesh = Mesh::default();
    for (i, (t, c)) in stops.iter().enumerate() {
        let (a, b) = if vertical {
            let y = rect.top() + rect.height() * t;
            (Pos2::new(rect.left(), y), Pos2::new(rect.right(), y))
        } else {
            let x = rect.left() + rect.width() * t;
            (Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom()))
        };
        mesh.colored_vertex(a, *c);
        mesh.colored_vertex(b, *c);
        if i > 0 {
            let k = (i as u32) * 2;
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k - 1, k + 1, k);
        }
    }
    painter.add(mesh);
}

/// Points around a rounded rectangle, clockwise from the top-left corner.
pub fn rounded_points(rect: Rect, radius: f32) -> Vec<Pos2> {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0).max(0.0);
    let mut pts = Vec::new();
    let steps = ((r * 0.6).ceil() as usize).clamp(3, 16);
    let corners = [
        (Pos2::new(rect.left() + r, rect.top() + r), std::f32::consts::PI),
        (Pos2::new(rect.right() - r, rect.top() + r), 1.5 * std::f32::consts::PI),
        (Pos2::new(rect.right() - r, rect.bottom() - r), 0.0),
        (Pos2::new(rect.left() + r, rect.bottom() - r), 0.5 * std::f32::consts::PI),
    ];
    for (c, start) in corners {
        for i in 0..=steps {
            let a = start + (i as f32 / steps as f32) * std::f32::consts::FRAC_PI_2;
            pts.push(Pos2::new(c.x + r * a.cos(), c.y + r * a.sin()));
        }
    }
    pts
}

/// Fills a rounded rectangle with a colour given per point, optionally textured.
pub fn rounded_fill(
    painter: &Painter,
    rect: Rect,
    radius: f32,
    color_at: impl Fn(Pos2) -> Color32,
    tex: Option<(TextureId, &dyn Fn(Pos2) -> Pos2)>,
) {
    painter.add(rounded_mesh(rect, radius, color_at, tex));
}

/// Keeps the part of a convex polygon between x0 and x1.
pub fn clip_x(poly: &[Pos2], x0: f32, x1: f32) -> Vec<Pos2> {
    fn clip(poly: &[Pos2], x: f32, keep_right: bool) -> Vec<Pos2> {
        let inside = |p: &Pos2| if keep_right { p.x >= x } else { p.x <= x };
        let mut out = Vec::new();
        for i in 0..poly.len() {
            let a = poly[i];
            let b = poly[(i + 1) % poly.len()];
            if inside(&a) {
                out.push(a);
            }
            if inside(&a) != inside(&b) {
                let t = (x - a.x) / (b.x - a.x);
                out.push(Pos2::new(x, a.y + (b.y - a.y) * t));
            }
        }
        out
    }
    let p = clip(poly, x0, true);
    if p.len() < 3 {
        return p;
    }
    clip(&p, x1, false)
}

/// A convex polygon as a fan, coloured per point.
pub fn fan(poly: &[Pos2], color_at: impl Fn(Pos2) -> Color32) -> Mesh {
    let mut mesh = Mesh::default();
    if poly.len() < 3 {
        return mesh;
    }
    for p in poly {
        mesh.colored_vertex(*p, color_at(*p));
    }
    for i in 1..poly.len() as u32 - 1 {
        mesh.add_triangle(0, i, i + 1);
    }
    mesh
}

/// A soft glow around a rounded rectangle (outside it only, like a CSS box-shadow).
pub fn glow_mesh(rect: Rect, radius: f32, blur: f32, offset: Vec2, color: Color32) -> Mesh {
    let inner = rounded_points(rect.translate(offset).shrink(blur * 0.3), (radius - blur * 0.3).max(0.0));
    let outer = rounded_points(rect.translate(offset).expand(blur), radius + blur);
    let mut mesh = Mesh::default();
    let n = inner.len().min(outer.len()) as u32;
    for i in 0..n as usize {
        mesh.colored_vertex(inner[i], color);
        mesh.colored_vertex(outer[i], Color32::TRANSPARENT);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        mesh.add_triangle(2 * i, 2 * i + 1, 2 * j);
        mesh.add_triangle(2 * i + 1, 2 * j + 1, 2 * j);
    }
    mesh
}

/// Applies a point transform to every vertex.
pub fn transform_mesh(mesh: &mut Mesh, f: &dyn Fn(Pos2) -> Pos2) {
    for v in mesh.vertices.iter_mut() {
        v.pos = f(v.pos);
    }
}

pub fn rounded_mesh(
    rect: Rect,
    radius: f32,
    color_at: impl Fn(Pos2) -> Color32,
    tex: Option<(TextureId, &dyn Fn(Pos2) -> Pos2)>,
) -> Mesh {
    let pts = rounded_points(rect, radius);
    let mut mesh = match tex {
        Some((id, _)) => Mesh::with_texture(id),
        None => Mesh::default(),
    };
    let uv = |p: Pos2| match &tex {
        Some((_, f)) => f(p),
        None => WHITE_UV,
    };
    let c = rect.center();
    mesh.vertices.push(Vertex { pos: c, uv: uv(c), color: color_at(c) });
    for p in &pts {
        mesh.vertices.push(Vertex { pos: *p, uv: uv(*p), color: color_at(*p) });
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    mesh
}

/// A linear CSS gradient at `deg` degrees (0 = to top, 90 = to right, 180 = to bottom) inside `rect`:
/// returns the colour at a point.
pub fn css_linear(rect: Rect, deg: f32, stops: &[(f32, Color32)]) -> impl Fn(Pos2) -> Color32 + '_ {
    let a = deg.to_radians();
    let dir = Vec2::new(a.sin(), -a.cos());
    let half = (rect.width() * dir.x.abs() + rect.height() * dir.y.abs()) / 2.0;
    let c = rect.center();
    move |p: Pos2| {
        let d = (p - c).dot(dir);
        stops_at(stops, (d + half) / (2.0 * half).max(1e-3))
    }
}

pub fn rounded_outline(painter: &Painter, rect: Rect, radius: f32, width: f32, color: Color32) {
    let mut pts = rounded_points(rect.shrink(width / 2.0), radius - width / 2.0);
    pts.push(pts[0]);
    painter.add(egui::Shape::line(pts, egui::Stroke::new(width, color)));
}

/// A soft drop shadow under a rounded rectangle.
pub fn soft_shadow(painter: &Painter, rect: Rect, radius: f32, offset_y: f32, blur: f32, color: Color32) {
    let shadow = egui::epaint::Shadow {
        offset: [0, offset_y.round().clamp(-127.0, 127.0) as i8],
        blur: blur.round().clamp(0.0, 255.0) as u8,
        spread: 0,
        color,
    };
    painter.add(shadow.as_shape(rect, egui::CornerRadius::same(radius.round().clamp(0.0, 255.0) as u8)));
}

/// Five-pointed star (★) or four-pointed sparkle (✦) centred at `c`.
pub fn star(painter: &Painter, c: Pos2, size: f32, points: usize, rot: f32, color: Color32) {
    let outer = size / 2.0;
    let inner = if points == 4 { outer * 0.32 } else { outer * 0.42 };
    let mut mesh = Mesh::default();
    mesh.colored_vertex(c, color);
    let n = points * 2;
    for i in 0..n {
        let a = rot - std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / points as f32;
        let r = if i % 2 == 0 { outer } else { inner };
        mesh.colored_vertex(c + Vec2::new(a.cos(), a.sin()) * r, color);
    }
    for i in 0..n as u32 {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n as u32);
    }
    painter.add(mesh);
}

/// SVG drawings rendered to textures, cached by name and pixel size.
#[derive(Default)]
pub struct Svgs {
    cache: HashMap<(String, u32, u32), TextureHandle>,
}

impl Svgs {
    pub fn get(&mut self, ctx: &egui::Context, name: &str, svg: &str, w: u32, h: u32) -> Option<TextureId> {
        let w = w.clamp(1, 4096);
        let h = h.clamp(1, 4096);
        let key = (name.to_string(), w, h);
        if let Some(t) = self.cache.get(&key) {
            return Some(t.id());
        }
        let img = render_svg(svg, w, h)?;
        let tex = ctx.load_texture(name, img, TextureOptions::LINEAR);
        let id = tex.id();
        // Forget older sizes of the same drawing.
        self.cache.retain(|k, _| k.0 != name);
        self.cache.insert(key, tex);
        Some(id)
    }

    /// Draws an icon (white in the SVG) tinted with `color`, centred in `rect`.
    pub fn icon(&mut self, painter: &Painter, name: &str, svg: &str, rect: Rect, color: Color32, ppp: f32) {
        let w = (rect.width() * ppp).round() as u32;
        let h = (rect.height() * ppp).round() as u32;
        if let Some(id) = self.get(painter.ctx(), name, svg, w, h) {
            painter.image(id, rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), color);
        }
    }
}

pub fn render_svg(svg: &str, w: u32, h: u32) -> Option<ColorImage> {
    let opt = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_str(svg, &opt, &resvg::usvg::Resolvers::default()).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
    let size = tree.size();
    let t = resvg::tiny_skia::Transform::from_scale(w as f32 / size.width(), h as f32 / size.height());
    resvg::render(&tree, t, &mut pixmap.as_mut());
    // tiny-skia gives premultiplied RGBA, which is what egui wants.
    let pixels = pixmap
        .data()
        .chunks_exact(4)
        .map(|p| Color32::from_rgba_premultiplied(p[0], p[1], p[2], p[3]))
        .collect();
    Some(ColorImage { size: [w as usize, h as usize], pixels })
}

/// The icons of the TV app (24x24 line drawings), drawn in white.
pub mod icons {
    fn stroke(body: &str, width: f32) -> String {
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"##
        )
    }
    fn fill(body: &str) -> String {
        format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#fff">{body}</svg>"##)
    }
    pub fn play() -> String {
        fill(r#"<path d="M8 5.5v13l11-6.5z"/>"#)
    }
    pub fn pause() -> String {
        fill(r#"<rect x="6.5" y="5" width="4" height="14" rx="1"/><rect x="13.5" y="5" width="4" height="14" rx="1"/>"#)
    }
    pub fn prev() -> String {
        fill(r#"<path d="M18 6v12l-9-6zM6 6h2.5v12H6z"/>"#)
    }
    pub fn next() -> String {
        fill(r#"<path d="M6 6v12l9-6zM15.5 6H18v12h-2.5z"/>"#)
    }
    pub fn close() -> String {
        stroke(r#"<path d="M6 6l12 12M18 6L6 18"/>"#, 2.4)
    }
    pub fn mic() -> String {
        stroke(r#"<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21M8.5 21h7"/>"#, 1.8)
    }
    pub fn ps5() -> String {
        stroke(
            r#"<path d="M7 6.5h10a5 5 0 0 1 4.9 4l.9 5a2.6 2.6 0 0 1-4.5 2.2L15.8 15H8.2l-2.5 2.7a2.6 2.6 0 0 1-4.5-2.2l.9-5A5 5 0 0 1 7 6.5z"/><path d="M7 9v4M5 11h4"/><circle cx="15.5" cy="10" r=".6"/><circle cx="18" cy="12" r=".6"/>"#,
            1.6,
        )
    }
    pub fn live() -> String {
        stroke(r#"<rect x="2.5" y="7" width="19" height="13" rx="2.5"/><path d="M8 2.5l4 4.5 4-4.5"/>"#, 1.6)
    }
    pub fn gear() -> String {
        stroke(
            r#"<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/>"#,
            2.0,
        )
    }
    pub fn hilal() -> String {
        fill(r#"<path d="M14.8 2.4a9.8 9.8 0 1 0 6.8 15.2 8.2 8.2 0 0 1-6.8-15.2z"/>"#)
    }
    pub fn tv() -> String {
        stroke(r#"<rect x="2.5" y="4" width="19" height="13" rx="2"/><path d="M8 21h8M12 17v4"/>"#, 1.8)
    }
    /// Open-Meteo weather code to a small line icon (index.html, weatherIcon).
    pub fn weather(code: i64, day: bool) -> String {
        let cloud = r#"<path d="M7 17h10a3.5 3.5 0 0 0 .3-7A5.5 5.5 0 0 0 6.7 9.2 3.9 3.9 0 0 0 7 17z"/>"#;
        let shape = if code == 0 || code == 1 {
            if day {
                r#"<circle cx="12" cy="12" r="4"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3M5 5l2 2M17 17l2 2M5 19l2-2M17 7l2-2"/>"#.to_string()
            } else {
                r#"<path d="M20 14.5A8.5 8.5 0 0 1 9.5 4a8.5 8.5 0 1 0 10.5 10.5z"/>"#.to_string()
            }
        } else if code == 45 || code == 48 {
            r#"<path d="M4 9h16M3 13h18M5 17h14"/>"#.to_string()
        } else if code >= 95 {
            format!(r#"{cloud}<path d="M12.5 17l-2 3.5h3l-2 3"/>"#)
        } else if (71..=77).contains(&code) || code == 85 || code == 86 {
            format!(r#"{cloud}<path d="M8 20.5h.1M12 22h.1M16 20.5h.1"/>"#)
        } else if code >= 51 {
            format!(r#"{cloud}<path d="M8 19.5l-1 3M12.5 19.5l-1 3M17 19.5l-1 3"/>"#)
        } else {
            cloud.to_string()
        };
        stroke(&shape, 1.8)
    }
    /// The crescent of the adhan screen: a gold circle with the moon's own disc cut out.
    pub fn moon() -> String {
        // .moon: 6vw disc; box-shadow -1.5vw 1vw #ffe7a3 (25% and 16.7% of its size).
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-40 -30 140 140"><defs><mask id="m"><rect x="-40" y="-30" width="140" height="140" fill="#fff"/><circle cx="50" cy="50" r="50" fill="#000"/></mask></defs><circle cx="25" cy="66.7" r="50" fill="#ffe7a3" mask="url(#m)"/></svg>"##.to_string()
    }
}
