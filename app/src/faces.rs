// Rookery — agent faces.
//
// A rookery is a colony of rooks, so every agent is a bird: one of eight
// heads (rook, crested, owl, chick, puffin, heron, parrot, kiwi) in one of
// twelve colours. Heads are drawn from shapes with soft shading, so they stay
// crisp from a 16 px list icon up to the big face in the agent builder,
// where they blink and watch the pointer.

use egui::{epaint::Mesh, Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2};

pub const SHAPES: [&str; 8] = ["Rook", "Crest", "Owl", "Chick", "Puffin", "Heron", "Parrot", "Kiwi"];

/// The colours, in an order where the first eight match the old palettes.
pub const COLORS: [(&str, (u8, u8, u8)); 12] = [
    ("Marigold", (238, 168, 66)),
    ("Violet", (124, 118, 236)),
    ("Fern", (92, 176, 118)),
    ("Ember", (232, 102, 76)),
    ("Cornflower", (78, 158, 232)),
    ("Blush", (226, 110, 156)),
    ("Lime", (172, 200, 64)),
    ("Sand", (214, 178, 128)),
    ("Plum", (168, 96, 206)),
    ("Teal", (46, 176, 168)),
    ("Slate", (118, 132, 156)),
    ("Ink", (78, 86, 128)),
];

pub fn color(i: usize) -> Color32 {
    let (_, (r, g, b)) = COLORS[i % COLORS.len()];
    Color32::from_rgb(r, g, b)
}

/// How a face moves: 0 = eyes open, 1 = shut; `look` nudges the pupils (-1..1).
#[derive(Clone, Copy, Default)]
pub struct Pose {
    pub blink: f32,
    pub look: Vec2,
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}
fn lighter(c: Color32, t: f32) -> Color32 {
    mix(c, Color32::WHITE, t)
}
fn darker(c: Color32, t: f32) -> Color32 {
    mix(c, Color32::BLACK, t)
}

/// A shaded ellipse: light from the top left, a darker rim.
fn ball(p: &Painter, c: Pos2, rx: f32, ry: f32, col: Color32) {
    let mut m = Mesh::default();
    let hi = c + Vec2::new(-rx * 0.28, -ry * 0.32);
    m.colored_vertex(hi, lighter(col, 0.22));
    let n = 40;
    for i in 0..=n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        let (s, co) = a.sin_cos();
        let pt = c + Vec2::new(co * rx, s * ry);
        // the top-left of the rim catches light, the bottom-right falls off
        let lit = (-(co * 0.6 + s * 0.8)).max(0.0);
        m.colored_vertex(pt, mix(darker(col, 0.16), lighter(col, 0.06), lit));
    }
    for i in 1..=n as u32 {
        m.add_triangle(0, i, i + 1);
    }
    p.add(Shape::mesh(m));
}

fn flat_ellipse(p: &Painter, c: Pos2, rx: f32, ry: f32, col: Color32) {
    let pts: Vec<Pos2> = (0..32)
        .map(|i| {
            let a = i as f32 / 32.0 * std::f32::consts::TAU;
            c + Vec2::new(a.cos() * rx, a.sin() * ry)
        })
        .collect();
    p.add(Shape::convex_polygon(pts, col, Stroke::NONE));
}

fn poly(p: &Painter, pts: Vec<Pos2>, col: Color32) {
    p.add(Shape::convex_polygon(pts, col, Stroke::NONE));
}

/// An eye: white, pupil, a spark of light. Closes downwards when blinking.
fn eye(p: &Painter, c: Pos2, r: f32, pose: Pose, ink: Color32) {
    let open = (1.0 - pose.blink).clamp(0.08, 1.0);
    if open <= 0.1 {
        p.line_segment([c - Vec2::new(r, 0.0), c + Vec2::new(r, 0.0)], Stroke::new(r * 0.45, ink));
        return;
    }
    flat_ellipse(p, c, r, r * open, Color32::from_rgb(250, 247, 240));
    let pc = c + Vec2::new(pose.look.x * r * 0.32, pose.look.y * r * 0.32 * open);
    flat_ellipse(p, pc, r * 0.56, r * 0.56 * open, ink);
    p.circle_filled(pc + Vec2::new(-r * 0.2, -r * 0.22 * open), r * 0.18, crate::theme::rgba(255, 255, 255, 230));
}

/// Draw the face for `shape` and colour index `ci` filling `rect`.
pub fn draw(p: &Painter, rect: Rect, shape: usize, ci: usize, pose: Pose) {
    // the 3D bird's face where 3D works: the same bird as everywhere else
    if p.clip_rect().intersects(rect) && crate::home::face_3d(p, rect, shape as u64, ci, false) {
        return;
    }
    let s = rect.width().min(rect.height());
    let r = Rect::from_center_size(rect.center(), Vec2::splat(s));
    let col = color(ci);
    let dark = crate::theme::is_dark();
    // the tile: a soft wash of the bird's own colour
    let tile = if dark { mix(Color32::from_rgb(24, 33, 45), col, 0.26) } else { mix(Color32::from_rgb(252, 250, 246), col, 0.22) };
    p.rect_filled(r, egui::Rounding::same(s * 0.3), tile);
    let u = s * 0.40; // unit: half the head's room
    let o = r.center() + Vec2::new(-s * 0.05, s * 0.04);
    let at = |x: f32, y: f32| o + Vec2::new(x * u, y * u);
    let ink = Color32::from_rgb(28, 30, 38);
    let beak = Color32::from_rgb(242, 214, 150);
    let head = col;
    // a soft shadow under the head
    flat_ellipse(p, at(0.0, 0.86), u * 0.62, u * 0.12, crate::theme::rgba(0, 0, 0, if dark { 60 } else { 28 }));
    match shape % SHAPES.len() {
        // Rook: round head, long pale beak
        0 => {
            ball(p, at(0.0, 0.0), u * 0.66, u * 0.64, head);
            poly(p, vec![at(0.46, -0.16), at(1.08, 0.10), at(0.46, 0.26)], beak);
            p.line_segment([at(0.5, 0.06), at(1.0, 0.1)], Stroke::new(u * 0.035, darker(beak, 0.3)));
            eye(p, at(0.18, -0.16), u * 0.17, pose, ink);
        }
        // Crest: a three-feather tuft
        1 => {
            for (bx, tx, ty) in [(-0.38, -0.78, -1.02), (-0.14, -0.36, -1.12), (0.1, 0.06, -1.02)] {
                poly(p, vec![at(bx - 0.14, -0.42), at(tx, ty), at(bx + 0.16, -0.46)], darker(head, 0.12));
            }
            ball(p, at(0.0, 0.02), u * 0.64, u * 0.62, head);
            poly(p, vec![at(0.5, -0.08), at(0.86, 0.1), at(0.5, 0.24)], beak);
            eye(p, at(0.2, -0.12), u * 0.17, pose, ink);
        }
        // Owl: front-on, two big eyes, ear tufts
        2 => {
            poly(p, vec![at(-0.62, -0.3), at(-0.6, -0.92), at(-0.22, -0.5)], darker(head, 0.14));
            poly(p, vec![at(0.62, -0.3), at(0.6, -0.92), at(0.22, -0.5)], darker(head, 0.14));
            ball(p, at(0.0, 0.04), u * 0.74, u * 0.66, head);
            flat_ellipse(p, at(-0.28, -0.04), u * 0.27, u * 0.27, lighter(head, 0.45));
            flat_ellipse(p, at(0.28, -0.04), u * 0.27, u * 0.27, lighter(head, 0.45));
            eye(p, at(-0.28, -0.04), u * 0.19, pose, ink);
            eye(p, at(0.28, -0.04), u * 0.19, pose, ink);
            poly(p, vec![at(-0.09, 0.2), at(0.09, 0.2), at(0.0, 0.4)], beak);
        }
        // Chick: an egg with a curl and a tiny beak
        3 => {
            ball(p, at(0.0, 0.06), u * 0.6, u * 0.7, lighter(head, 0.12));
            let curl: Vec<Pos2> = (0..14)
                .map(|i| {
                    let a = 3.4 + i as f32 * 0.32;
                    at(0.02 + a.cos() * 0.16, -0.78 + a.sin() * 0.16 - i as f32 * 0.008)
                })
                .collect();
            p.add(Shape::line(curl, Stroke::new(u * 0.08, darker(head, 0.2))));
            eye(p, at(-0.2, -0.06), u * 0.13, pose, ink);
            eye(p, at(0.24, -0.06), u * 0.13, pose, ink);
            poly(p, vec![at(-0.04, 0.12), at(0.16, 0.12), at(0.06, 0.3)], Color32::from_rgb(244, 150, 64));
            flat_ellipse(p, at(-0.4, 0.2), u * 0.1, u * 0.06, crate::theme::rgba(255, 120, 120, 90));
        }
        // Puffin: a big striped beak
        4 => {
            ball(p, at(-0.04, 0.0), u * 0.64, u * 0.64, head);
            flat_ellipse(p, at(0.12, 0.0), u * 0.36, u * 0.38, lighter(head, 0.55));
            poly(p, vec![at(0.44, -0.34), at(1.0, 0.08), at(0.44, 0.4)], Color32::from_rgb(244, 124, 52));
            poly(p, vec![at(0.44, -0.34), at(0.62, -0.2), at(0.62, 0.26), at(0.44, 0.4)], Color32::from_rgb(248, 196, 72));
            eye(p, at(0.14, -0.14), u * 0.15, pose, ink);
        }
        // Heron: a high head, a long thin beak, a trailing plume
        5 => {
            p.add(Shape::line(vec![at(-0.3, -0.5), at(-0.8, -0.72), at(-1.06, -0.66)], Stroke::new(u * 0.07, darker(head, 0.2))));
            ball(p, at(-0.04, -0.06), u * 0.56, u * 0.56, head);
            poly(p, vec![at(0.4, -0.12), at(1.12, 0.02), at(0.4, 0.12)], beak);
            eye(p, at(0.12, -0.18), u * 0.15, pose, ink);
            flat_ellipse(p, at(-0.06, 0.62), u * 0.3, u * 0.14, darker(head, 0.1));
        }
        // Parrot: a hooked beak and a pale cheek
        6 => {
            ball(p, at(-0.04, 0.02), u * 0.66, u * 0.64, head);
            flat_ellipse(p, at(0.18, -0.08), u * 0.3, u * 0.28, lighter(head, 0.6));
            poly(
                p,
                vec![at(0.4, -0.26), at(0.72, -0.24), at(0.9, -0.04), at(0.86, 0.22), at(0.72, 0.3), at(0.44, 0.2)],
                Color32::from_rgb(60, 62, 72),
            );
            poly(p, vec![at(0.72, 0.3), at(0.86, 0.22), at(0.8, 0.4)], Color32::from_rgb(60, 62, 72));
            eye(p, at(0.16, -0.1), u * 0.14, pose, ink);
        }
        // Kiwi: low and round, a long curved beak
        _ => {
            ball(p, at(-0.12, 0.14), u * 0.72, u * 0.54, head);
            let bk: Vec<Pos2> = (0..12)
                .map(|i| {
                    let t = i as f32 / 11.0;
                    at(0.5 + t * 0.56, 0.1 + t * t * 0.5)
                })
                .collect();
            p.add(Shape::line(bk, Stroke::new(u * 0.1, beak)));
            eye(p, at(0.22, -0.04), u * 0.13, pose, ink);
        }
    }
}
