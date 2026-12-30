//! A small 2D drawing surface in the manner of the HTML canvas, built on
//! egui shapes. The house and its birds were designed as canvas drawings
//! (the mockup David chose); this lets their recipes be ported line by line:
//! a transform stack, paths of lines, curves, ellipses and rounded boxes,
//! fills (flat or a vertical gradient), strokes with round caps, convex
//! clips, and a global alpha. Shapes are collected, not painted, so a still
//! layer can be built once and kept (see `Layer`).

use egui::{epaint::Mesh, Color32, Pos2, Rect, Shape, Stroke, Vec2};

pub const TAU: f32 = std::f32::consts::TAU;
pub const PI: f32 = std::f32::consts::PI;

/// A colour from 0xRRGGBB.
pub const fn hx(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

/// The mockup's seeded random: the same number for the same seed, always.
pub fn rnd(s: f32) -> f32 {
    let x = (s as f64 * 127.1 + 311.7).sin() * 43758.5453;
    (x - x.floor()) as f32
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn ease(t: f32) -> f32 {
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

#[derive(Clone, Copy, Debug)]
struct Affine([f32; 6]);

impl Affine {
    const ID: Affine = Affine([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    fn mul(self, o: Affine) -> Affine {
        let [a, b, c, d, e, f] = self.0;
        let [a2, b2, c2, d2, e2, f2] = o.0;
        Affine([a * a2 + c * b2, b * a2 + d * b2, a * c2 + c * d2, b * c2 + d * d2, a * e2 + c * f2 + e, b * e2 + d * f2 + f])
    }
    fn apply(self, x: f32, y: f32) -> Pos2 {
        let [a, b, c, d, e, f] = self.0;
        Pos2::new(a * x + c * y + e, b * x + d * y + f)
    }
    fn scale_len(self) -> f32 {
        let [a, b, c, d, ..] = self.0;
        (a * d - b * c).abs().sqrt()
    }
}

/// How a fill is coloured.
#[derive(Clone)]
pub enum Paint {
    Solid(Color32),
    /// A vertical gradient in screen space: from y0 to y1 through the stops.
    Vertical(f32, f32, Vec<Color32>),
}

impl From<Color32> for Paint {
    fn from(c: Color32) -> Self {
        Paint::Solid(c)
    }
}

impl Paint {
    fn at(&self, p: Pos2) -> Color32 {
        match self {
            Paint::Solid(c) => *c,
            Paint::Vertical(y0, y1, s) => {
                if s.len() == 1 {
                    return s[0];
                }
                let t = ((p.y - y0) / (y1 - y0).max(0.001)).clamp(0.0, 1.0) * (s.len() - 1) as f32;
                let i = (t.floor() as usize).min(s.len() - 2);
                mix(s[i], s[i + 1], t - i as f32)
            }
        }
    }
}

#[derive(Clone)]
struct State {
    t: Affine,
    clip: Option<Vec<Pos2>>,
    alpha: f32,
}

pub struct Canvas {
    st: State,
    stack: Vec<State>,
    path: Vec<Vec<Pos2>>,
    pub shapes: Vec<Shape>,
    /// Words to set after the shapes (the caller has the fonts):
    /// screen position, text, size, colour, anchor, strong.
    pub labels: Vec<Label>,
}

#[derive(Clone)]
pub struct Label {
    pub at: Pos2,
    pub text: String,
    pub size: f32,
    pub color: Color32,
    pub align: egui::Align2,
    pub strong: bool,
    /// A paper tag behind the words: its colour.
    pub tag: Option<Color32>,
    /// The most room the words may take, in screen terms: longer words
    /// end in an ellipsis.
    pub max_w: Option<f32>,
}

impl Default for Canvas {
    fn default() -> Self {
        Self::new()
    }
}

impl Canvas {
    pub fn new() -> Self {
        Canvas { st: State { t: Affine::ID, clip: None, alpha: 1.0 }, stack: Vec::new(), path: Vec::new(), shapes: Vec::new(), labels: Vec::new() }
    }

    // ------------------------------------------------------------ state

    pub fn save(&mut self) {
        self.stack.push(self.st.clone());
    }
    pub fn restore(&mut self) {
        if let Some(s) = self.stack.pop() {
            self.st = s;
        }
    }
    pub fn translate(&mut self, x: f32, y: f32) {
        self.st.t = self.st.t.mul(Affine([1.0, 0.0, 0.0, 1.0, x, y]));
    }
    pub fn scale(&mut self, sx: f32, sy: f32) {
        self.st.t = self.st.t.mul(Affine([sx, 0.0, 0.0, sy, 0.0, 0.0]));
    }
    pub fn rotate(&mut self, r: f32) {
        let (s, c) = r.sin_cos();
        self.st.t = self.st.t.mul(Affine([c, s, -s, c, 0.0, 0.0]));
    }
    pub fn set_alpha(&mut self, a: f32) {
        self.st.alpha = a.clamp(0.0, 1.0);
    }
    /// How many screen points one unit is, now.
    pub fn scale_now(&self) -> f32 {
        self.st.t.scale_len()
    }
    pub fn alpha(&self) -> f32 {
        self.st.alpha
    }
    fn pt(&self, x: f32, y: f32) -> Pos2 {
        self.st.t.apply(x, y)
    }

    // ------------------------------------------------------------ paths

    pub fn begin(&mut self) {
        self.path.clear();
    }
    pub fn move_to(&mut self, x: f32, y: f32) {
        let p = self.pt(x, y);
        self.path.push(vec![p]);
    }
    pub fn line_to(&mut self, x: f32, y: f32) {
        let p = self.pt(x, y);
        match self.path.last_mut() {
            Some(s) => s.push(p),
            None => self.path.push(vec![p]),
        }
    }
    fn last_user(&self) -> Option<(f32, f32)> {
        // invert the transform for the last point (only needed for curves)
        let p = *self.path.last()?.last()?;
        let [a, b, c, d, e, f] = self.st.t.0;
        let det = a * d - b * c;
        if det.abs() < 1e-9 {
            return None;
        }
        let (x, y) = (p.x - e, p.y - f);
        Some(((d * x - c * y) / det, (-b * x + a * y) / det))
    }
    pub fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (x0, y0) = self.last_user().unwrap_or((cx, cy));
        for i in 1..=14 {
            let t = i as f32 / 14.0;
            let u = 1.0 - t;
            self.line_to(u * u * x0 + 2.0 * u * t * cx + t * t * x, u * u * y0 + 2.0 * u * t * cy + t * t * y);
        }
    }
    /// An arc around (x, y) from a0 to a1 (clockwise in screen terms, as the canvas).
    pub fn arc(&mut self, x: f32, y: f32, r: f32, a0: f32, a1: f32) {
        let n = (((a1 - a0).abs() / TAU) * 40.0).ceil().max(4.0) as usize;
        for i in 0..=n {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            let (px, py) = (x + a.cos() * r, y + a.sin() * r);
            if i == 0 && self.path.last().map_or(true, |s| s.is_empty()) {
                self.move_to(px, py);
            } else {
                self.line_to(px, py);
            }
        }
    }
    pub fn ellipse_path(&mut self, x: f32, y: f32, rx: f32, ry: f32, rot: f32) {
        let (s, c) = rot.sin_cos();
        let n = 40;
        let mut v = Vec::with_capacity(n);
        for i in 0..n {
            let a = i as f32 / n as f32 * TAU;
            let (ex, ey) = (a.cos() * rx.max(0.0), a.sin() * ry.max(0.0));
            v.push(self.pt(x + ex * c - ey * s, y + ex * s + ey * c));
        }
        self.path.push(v);
    }
    pub fn rect_path(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.path.push(vec![self.pt(x, y), self.pt(x + w, y), self.pt(x + w, y + h), self.pt(x, y + h)]);
    }
    /// A rounded box; radii top-left, top-right, bottom-right, bottom-left.
    pub fn round_rect_path(&mut self, x: f32, y: f32, w: f32, h: f32, r: [f32; 4]) {
        let lim = (w.abs() / 2.0).min(h.abs() / 2.0);
        let r = r.map(|v| v.clamp(0.0, lim));
        let mut v = Vec::new();
        let corner = |v: &mut Vec<Pos2>, cx: f32, cy: f32, rr: f32, a0: f32| {
            if rr <= 0.01 {
                v.push(self.pt(cx, cy));
                return;
            }
            for i in 0..=6 {
                let a = a0 + (PI / 2.0) * i as f32 / 6.0;
                v.push(self.pt(cx + a.cos() * rr, cy + a.sin() * rr));
            }
        };
        let fix = |cx: f32, cy: f32, rr: f32, dx: f32, dy: f32| if rr <= 0.01 { (cx, cy) } else { (cx + dx * rr, cy + dy * rr) };
        let (a, b) = fix(x, y, r[0], 1.0, 1.0);
        corner(&mut v, a, b, r[0], PI);
        let (a, b) = fix(x + w, y, r[1], -1.0, 1.0);
        corner(&mut v, a, b, r[1], -PI / 2.0);
        let (a, b) = fix(x + w, y + h, r[2], -1.0, -1.0);
        corner(&mut v, a, b, r[2], 0.0);
        let (a, b) = fix(x, y + h, r[3], 1.0, -1.0);
        corner(&mut v, a, b, r[3], PI / 2.0);
        self.path.push(v);
    }

    // ------------------------------------------------------------ painting

    /// A picture in the box (x, y, w, h), through the current transform;
    /// `flip` mirrors it left to right.
    pub fn image(&mut self, x: f32, y: f32, w: f32, h: f32, tex: egui::TextureId, flip: bool) {
        let col = self.tint(Color32::WHITE);
        let (u0, u1) = if flip { (1.0, 0.0) } else { (0.0, 1.0) };
        let mut m = Mesh::with_texture(tex);
        let corners = [(x, y, u0, 0.0), (x + w, y, u1, 0.0), (x + w, y + h, u1, 1.0), (x, y + h, u0, 1.0)];
        for (px, py, u, v) in corners {
            m.vertices.push(egui::epaint::Vertex { pos: self.pt(px, py), uv: egui::pos2(u, v), color: col });
        }
        m.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
        self.shapes.push(Shape::mesh(m));
    }

    fn tint(&self, c: Color32) -> Color32 {
        if self.st.alpha >= 0.999 {
            c
        } else {
            c.gamma_multiply(self.st.alpha)
        }
    }

    pub fn fill(&mut self, paint: impl Into<Paint>) {
        let paint = paint.into();
        let subs = std::mem::take(&mut self.path);
        for poly in subs {
            let poly = match &self.st.clip {
                Some(c) => clip_poly(&poly, c),
                None => poly,
            };
            if poly.len() < 3 {
                continue;
            }
            let mut m = Mesh::default();
            for p in &poly {
                m.colored_vertex(*p, self.tint(paint.at(*p)));
            }
            for [a, b, c] in triangulate(&poly) {
                m.add_triangle(a, b, c);
            }
            self.shapes.push(Shape::mesh(m));
        }
        self.path.clear();
    }

    /// Stroke the path. `round` adds round caps and joins.
    pub fn stroke(&mut self, width: f32, color: Color32, round: bool) {
        let w = width * self.st.t.scale_len();
        let col = self.tint(color);
        let subs = std::mem::take(&mut self.path);
        for line in subs {
            let pieces: Vec<Vec<Pos2>> = match &self.st.clip {
                Some(c) => clip_line(&line, c),
                None => vec![line],
            };
            for l in pieces {
                if l.len() < 2 {
                    continue;
                }
                if round && w > 1.5 {
                    for p in [l[0], *l.last().unwrap()] {
                        self.shapes.push(Shape::circle_filled(p, w / 2.0, col));
                    }
                    for p in &l[1..l.len() - 1] {
                        self.shapes.push(Shape::circle_filled(*p, w / 2.0 * 0.98, col));
                    }
                }
                self.shapes.push(Shape::line(l, Stroke::new(w, col)));
            }
        }
    }

    /// Stroke a closed path (its last point joins its first).
    pub fn stroke_closed(&mut self, width: f32, color: Color32) {
        for s in self.path.iter_mut() {
            if let Some(f) = s.first().copied() {
                s.push(f);
            }
        }
        self.stroke(width, color, false);
    }

    /// Clip everything after this (until restore) to the current path,
    /// which must be convex (an ellipse, a circle, a box).
    pub fn clip(&mut self) {
        let Some(poly) = self.path.first().cloned() else { return };
        let poly = ensure_ccw(poly);
        self.st.clip = Some(match &self.st.clip {
            Some(c) => clip_poly(&poly, c),
            None => poly,
        });
        self.path.clear();
    }

    // ------------------------------------------------------------ helpers from the mockup

    pub fn ell(&mut self, x: f32, y: f32, rx: f32, ry: f32, f: impl Into<Paint>) {
        self.ell_r(x, y, rx, ry, f, 0.0)
    }
    pub fn ell_r(&mut self, x: f32, y: f32, rx: f32, ry: f32, f: impl Into<Paint>, rot: f32) {
        self.begin();
        self.ellipse_path(x, y, rx, ry, rot);
        self.fill(f);
    }
    pub fn bx(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, f: impl Into<Paint>) {
        self.begin();
        self.round_rect_path(x, y, w, h, [r; 4]);
        self.fill(f);
    }
    pub fn bx4(&mut self, x: f32, y: f32, w: f32, h: f32, r: [f32; 4], f: impl Into<Paint>) {
        self.begin();
        self.round_rect_path(x, y, w, h, r);
        self.fill(f);
    }
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, f: impl Into<Paint>) {
        self.begin();
        self.rect_path(x, y, w, h);
        self.fill(f);
    }
    pub fn poly(&mut self, p: &[(f32, f32)], f: impl Into<Paint>) {
        self.begin();
        for (i, (x, y)) in p.iter().enumerate() {
            if i == 0 {
                self.move_to(*x, *y)
            } else {
                self.line_to(*x, *y)
            }
        }
        self.fill(f);
    }
    pub fn line(&mut self, pts: &[(f32, f32)], w: f32, c: Color32, round: bool) {
        self.begin();
        for (i, (x, y)) in pts.iter().enumerate() {
            if i == 0 {
                self.move_to(*x, *y)
            } else {
                self.line_to(*x, *y)
            }
        }
        self.stroke(w, c, round);
    }
    /// A box filled with a radial glow from (cx, cy): `inner` at the centre,
    /// fading to `outer` at radius r.
    pub fn radial_box(&mut self, x: f32, y: f32, w: f32, h: f32, cx: f32, cy: f32, r: f32, inner: Color32, outer: Color32) {
        let (nx, ny) = (14, 10);
        let mut m = Mesh::default();
        let c = self.pt(cx, cy);
        let rr = r * self.st.t.scale_len();
        for j in 0..=ny {
            for i in 0..=nx {
                let p = self.pt(x + w * i as f32 / nx as f32, y + h * j as f32 / ny as f32);
                let t = ((p - c).length() / rr).clamp(0.0, 1.0);
                m.colored_vertex(p, self.tint(mix(inner, outer, t)));
            }
        }
        for j in 0..ny {
            for i in 0..nx {
                let a = j * (nx + 1) + i;
                m.add_triangle(a, a + 1, a + nx + 1);
                m.add_triangle(a + 1, a + nx + 2, a + nx + 1);
            }
        }
        self.shapes.push(Shape::mesh(m));
    }
    /// A vertical gradient from y0 to y1 (in drawing units) through the stops.
    pub fn vgrad(&self, y0: f32, y1: f32, stops: &[Color32]) -> Paint {
        Paint::Vertical(self.pt(0.0, y0).y, self.pt(0.0, y1).y, stops.to_vec())
    }
    /// Words at (x, y), set later by whoever paints the shapes.
    pub fn label(&mut self, x: f32, y: f32, text: &str, size: f32, color: Color32, align: egui::Align2, strong: bool) {
        let at = self.pt(x, y);
        let size = size * self.st.t.scale_len();
        self.labels.push(Label { at, text: text.to_string(), size, color: self.tint(color), align, strong, tag: None, max_w: None });
    }
    /// A label that ends in an ellipsis past `max_w` (in canvas terms).
    pub fn label_fit(&mut self, x: f32, y: f32, text: &str, size: f32, color: Color32, align: egui::Align2, strong: bool, max_w: f32) {
        let k = self.st.t.scale_len();
        self.label(x, y, text, size, color, align, strong);
        if let Some(l) = self.labels.last_mut() {
            l.max_w = Some(max_w * k);
        }
    }
    /// A name on a small paper tag, its top-left corner at (x, y).
    pub fn tag(&mut self, x: f32, y: f32, text: &str, size: f32, color: Color32, paper: Color32) {
        let at = self.pt(x, y);
        let size = size * self.st.t.scale_len();
        self.labels.push(Label { at, text: text.to_string(), size, color, align: egui::Align2::LEFT_TOP, strong: true, tag: Some(self.tint(paper)), max_w: None });
    }
}

// ------------------------------------------------------------ geometry

fn area(p: &[Pos2]) -> f32 {
    let mut a = 0.0;
    for i in 0..p.len() {
        let (u, v) = (p[i], p[(i + 1) % p.len()]);
        a += u.x * v.y - v.x * u.y;
    }
    a / 2.0
}

fn ensure_ccw(mut p: Vec<Pos2>) -> Vec<Pos2> {
    if area(&p) < 0.0 {
        p.reverse();
    }
    p
}

/// Sutherland–Hodgman: `subject` clipped by the convex polygon `clip`.
fn clip_poly(subject: &[Pos2], clip: &[Pos2]) -> Vec<Pos2> {
    if clip.len() < 3 {
        return Vec::new();
    }
    let clip = if area(clip) < 0.0 { clip.iter().rev().copied().collect::<Vec<_>>() } else { clip.to_vec() };
    let mut out = subject.to_vec();
    for i in 0..clip.len() {
        if out.is_empty() {
            break;
        }
        let (a, b) = (clip[i], clip[(i + 1) % clip.len()]);
        let inside = |p: Pos2| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x) >= 0.0;
        let cross = |p: Pos2, q: Pos2| {
            let (d1, d2) = (q - p, b - a);
            let den = d1.x * d2.y - d1.y * d2.x;
            if den.abs() < 1e-9 {
                return p;
            }
            let t = ((a.x - p.x) * d2.y - (a.y - p.y) * d2.x) / den;
            p + d1 * t
        };
        let input = std::mem::take(&mut out);
        for j in 0..input.len() {
            let (p, q) = (input[j], input[(j + 1) % input.len()]);
            match (inside(p), inside(q)) {
                (true, true) => out.push(q),
                (true, false) => out.push(cross(p, q)),
                (false, true) => {
                    out.push(cross(p, q));
                    out.push(q);
                }
                _ => {}
            }
        }
    }
    out
}

/// Cyrus–Beck: a polyline clipped by a convex polygon, as pieces.
fn clip_line(line: &[Pos2], clip: &[Pos2]) -> Vec<Vec<Pos2>> {
    let clip = if area(clip) < 0.0 { clip.iter().rev().copied().collect::<Vec<_>>() } else { clip.to_vec() };
    let mut out: Vec<Vec<Pos2>> = Vec::new();
    let mut cur: Vec<Pos2> = Vec::new();
    for w in line.windows(2) {
        let (p0, p1) = (w[0], w[1]);
        let d = p1 - p0;
        let (mut t0, mut t1) = (0.0_f32, 1.0_f32);
        let mut ok = true;
        for i in 0..clip.len() {
            let (a, b) = (clip[i], clip[(i + 1) % clip.len()]);
            let n = Vec2::new(-(b.y - a.y), b.x - a.x); // inward for ccw
            let num = n.dot(p0 - a);
            let den = n.dot(d);
            if den.abs() < 1e-9 {
                if num < 0.0 {
                    ok = false;
                    break;
                }
            } else {
                let t = -num / den;
                if den > 0.0 {
                    t0 = t0.max(t)
                } else {
                    t1 = t1.min(t)
                }
            }
        }
        if !ok || t0 > t1 {
            if cur.len() > 1 {
                out.push(std::mem::take(&mut cur));
            }
            cur.clear();
            continue;
        }
        let (a, b) = (p0 + d * t0, p0 + d * t1);
        if cur.last().map_or(true, |l| (*l - a).length() > 0.01) {
            if cur.len() > 1 {
                out.push(std::mem::take(&mut cur));
            }
            cur = vec![a];
        }
        cur.push(b);
        if t1 < 1.0 {
            out.push(std::mem::take(&mut cur));
        }
    }
    if cur.len() > 1 {
        out.push(cur);
    }
    out
}

fn is_convex(p: &[Pos2]) -> bool {
    let n = p.len();
    let mut sign = 0.0_f32;
    for i in 0..n {
        let (a, b, c) = (p[i], p[(i + 1) % n], p[(i + 2) % n]);
        let z = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x);
        if z.abs() > 1e-6 {
            if sign == 0.0 {
                sign = z.signum();
            } else if z.signum() != sign {
                return false;
            }
        }
    }
    true
}

/// Triangles for a simple polygon: a fan when convex, ear clipping otherwise.
fn triangulate(p: &[Pos2]) -> Vec<[u32; 3]> {
    let n = p.len();
    if is_convex(p) {
        return (1..n - 1).map(|i| [0, i as u32, i as u32 + 1]).collect();
    }
    let ccw = area(p) > 0.0;
    let mut idx: Vec<usize> = (0..n).collect();
    let mut out = Vec::new();
    let cross = |a: Pos2, b: Pos2, c: Pos2| (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    let mut guard = 0;
    while idx.len() > 3 && guard < n * n {
        guard += 1;
        let m = idx.len();
        let mut cut = None;
        for i in 0..m {
            let (ia, ib, ic) = (idx[(i + m - 1) % m], idx[i], idx[(i + 1) % m]);
            let (a, b, c) = (p[ia], p[ib], p[ic]);
            let z = cross(a, b, c);
            if (ccw && z <= 0.0) || (!ccw && z >= 0.0) {
                continue;
            }
            let inside = idx.iter().any(|&j| {
                if j == ia || j == ib || j == ic {
                    return false;
                }
                let q = p[j];
                let (d1, d2, d3) = (cross(a, b, q), cross(b, c, q), cross(c, a, q));
                if ccw {
                    d1 > 0.0 && d2 > 0.0 && d3 > 0.0
                } else {
                    d1 < 0.0 && d2 < 0.0 && d3 < 0.0
                }
            });
            if !inside {
                cut = Some(i);
                out.push([ia as u32, ib as u32, ic as u32]);
                break;
            }
        }
        match cut {
            Some(i) => {
                idx.remove(i);
            }
            None => break,
        }
    }
    if idx.len() == 3 {
        out.push([idx[0] as u32, idx[1] as u32, idx[2] as u32]);
    } else if idx.len() > 3 {
        // a self-touching outline: fall back to a fan for what's left
        for i in 1..idx.len() - 1 {
            out.push([idx[0] as u32, idx[i] as u32, idx[i + 1] as u32]);
        }
    }
    out
}

// ------------------------------------------------------------ still layers

thread_local! {
    static LAYERS: std::cell::RefCell<std::collections::HashMap<String, (String, Rect, std::sync::Arc<Vec<Shape>>)>> = Default::default();
}

/// A still layer: drawn once for a key and signature (size, evening), then
/// kept and only moved if its rect moves. Returns the shapes to paint.
pub fn layer(key: &str, sig: String, rect: Rect, paint: impl FnOnce(&mut Canvas)) -> std::sync::Arc<Vec<Shape>> {
    LAYERS.with(|l| {
        let mut l = l.borrow_mut();
        if let Some((s, r, shapes)) = l.get(key) {
            if *s == sig && (r.size() - rect.size()).length() < 0.5 {
                if (r.min - rect.min).length() < 0.01 {
                    return shapes.clone();
                }
                let d = rect.min - r.min;
                let moved: Vec<Shape> = shapes.iter().cloned().map(|mut s| {
                    s.translate(d);
                    s
                }).collect();
                let moved = std::sync::Arc::new(moved);
                l.insert(key.to_string(), (sig, rect, moved.clone()));
                return moved;
            }
        }
        let mut c = Canvas::new();
        c.translate(rect.min.x, rect.min.y);
        paint(&mut c);
        let shapes = std::sync::Arc::new(c.shapes);
        if l.len() > 256 {
            l.clear();
        }
        l.insert(key.to_string(), (sig, rect, shapes.clone()));
        shapes
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_concave_tail_fills_with_the_right_area() {
        // the bird's tail is concave; its triangles must cover its area once
        let p: Vec<Pos2> = [(-20.0, -34.0), (-52.0, -14.0), (-46.0, -6.0), (-38.0, -7.0), (-12.0, -14.0)].iter().map(|(x, y)| Pos2::new(*x, *y)).collect();
        let tris = triangulate(&p);
        let sum: f32 = tris.iter().map(|t| area(&[p[t[0] as usize], p[t[1] as usize], p[t[2] as usize]]).abs()).sum();
        assert!((sum - area(&p).abs()).abs() < 0.01, "{sum} vs {}", area(&p).abs());
    }

    #[test]
    fn clipping_a_box_by_a_circle_keeps_only_the_overlap() {
        let mut c = Canvas::new();
        c.begin();
        c.ellipse_path(0.0, 0.0, 10.0, 10.0, 0.0);
        c.clip();
        c.rect(0.0, 0.0, 50.0, 50.0, Color32::RED);
        let Shape::Mesh(m) = &c.shapes[0] else { panic!() };
        assert!(m.vertices.iter().all(|v| v.pos.x >= -0.01 && v.pos.y >= -0.01 && v.pos.to_vec2().length() <= 10.01));
    }

    #[test]
    fn a_line_leaving_a_clip_is_cut_at_its_edge() {
        let clip = ensure_ccw(vec![Pos2::new(0.0, 0.0), Pos2::new(10.0, 0.0), Pos2::new(10.0, 10.0), Pos2::new(0.0, 10.0)]);
        let parts = clip_line(&[Pos2::new(-5.0, 5.0), Pos2::new(15.0, 5.0)], &clip);
        assert_eq!(parts.len(), 1);
        assert!((parts[0][0].x - 0.0).abs() < 0.01 && (parts[0][1].x - 10.0).abs() < 0.01);
    }
}
