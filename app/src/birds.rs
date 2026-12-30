//! The birds, with whole bodies: a line-by-line port of the house mockup's
//! `bird()` (birds.js), plus the two kinds the mockup didn't draw, Crest and
//! Kiwi, in the same hand. A bird is about 100 units tall, standing with its
//! feet at (x, y).

use crate::canvas::{hx, mix, Canvas, PI, TAU};
use egui::Color32;

/// The eight kinds, in the order agents already store them (`seed % 8`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Rook,
    Crest,
    Owl,
    Chick,
    Puffin,
    Heron,
    Parrot,
    Kiwi,
}

impl Kind {
    pub const ALL: [Kind; 8] = [Kind::Rook, Kind::Crest, Kind::Owl, Kind::Chick, Kind::Puffin, Kind::Heron, Kind::Parrot, Kind::Kiwi];
    pub fn of(seed: u64) -> Kind {
        Kind::ALL[(seed % 8) as usize]
    }
}

/// A bird's three colours: body, its shade, and its belly.
#[derive(Clone, Copy, Debug)]
pub struct Plumage {
    pub c: Color32,
    pub d: Color32,
    pub b: Color32,
}

/// The twelve colours, in the order agents already store them. Each is the
/// mockup's colour where it had one; the rest are made the same way.
pub const PLUMAGE: [(u32, u32, u32); 12] = [
    (0xf0a92e, 0xc17a11, 0xfde6ad), // Marigold
    (0x7a63c9, 0x4f3d94, 0xd5cbf5), // Violet
    (0x5fa32f, 0x3b7018, 0xd9ec9f), // Fern
    (0xc9552f, 0x8c3417, 0xf7c9b0), // Ember
    (0x2a8fc4, 0x176089, 0xc2e6f7), // Cornflower
    (0xd2567a, 0x99304f, 0xf8c9d3), // Blush
    (0x9cbb32, 0x6c8a17, 0xe9f3b6), // Lime
    (0xcfa36c, 0x9a7240, 0xf6e6cc), // Sand
    (0x9a52c2, 0x67308a, 0xe8d0f4), // Plum
    (0x1d9a92, 0x0f6a68, 0xbdeae2), // Teal
    (0x5c6d88, 0x3a4760, 0xd3dbe7), // Slate
    (0x3f63b8, 0x27407f, 0xa9c0ee), // Ink
];

pub fn plumage(i: usize) -> Plumage {
    let (c, d, b) = PLUMAGE[i % PLUMAGE.len()];
    Plumage { c: hx(c), d: hx(d), b: hx(b) }
}

/// What a bird is doing: each one is drawn differently, and each one only
/// ever shows something true about its agent.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Act {
    /// Running a job: pecks, wing moves.
    #[default]
    Work,
    /// Idle or stopped: eyes shut, slow breath.
    Rest,
    /// Waiting on another agent or queued: looks up.
    Think,
    /// Answering in a room: beak moves.
    Talk,
    /// Needs the person: wing raised.
    Ask,
    /// Off duty by day: awake and calm, doing something of its own.
    Idle,
}

#[derive(Clone, Copy, Default)]
pub struct Opts {
    pub t: f32,
    pub id: f32,
    pub act: Act,
    /// 1 faces right, -1 faces left.
    pub dir: f32,
    pub fly: bool,
    pub letter: bool,
}

const LEG: Color32 = hx(0xe08a3a);
const INK: Color32 = hx(0x1b1d26);

/// Draw one bird with its feet at (x, y), `s` units per bird-unit.
pub fn bird(c: &mut Canvas, x: f32, y: f32, s: f32, kind: Kind, a: Plumage, o: Opts) {
    // the same 3D bird as everywhere else, as a picture, where 3D works
    if crate::alive::faces::sprite_bird(c, x, y, s, kind, a, &o) {
        return;
    }
    let (t, id, act) = (o.t, o.id, o.act);
    let dir = if o.dir == 0.0 { 1.0 } else { o.dir };
    let rest = act == Act::Rest;
    let calm = rest || act == Act::Idle;
    let br = (t * if calm { 1.1 } else { 2.1 } + id * 1.7).sin() * 1.3;
    let peck = if act == Act::Work { (t * 3.1 + id * 2.0).sin().max(0.0) * 5.0 } else { 0.0 };
    let up = if act == Act::Think { -4.0 } else { 0.0 };
    let blink = rest || (t * 0.9 + id * 1.37).rem_euclid(4.2) < 0.13;
    let heron = kind == Kind::Heron;
    let kiwi = kind == Kind::Kiwi;
    let fly = o.fly;
    c.save();
    c.translate(x, y);
    c.scale(s * dir, s);
    if fly {
        c.rotate(-0.18);
    }
    // tail (a kiwi has none)
    let fy = if fly { -8.0 } else { 0.0 };
    if !kiwi {
        c.poly(&[(-20.0, -34.0), (-52.0, -14.0 + fy), (-46.0, -6.0 + fy), (-38.0, -7.0), (-12.0, -14.0)], a.d);
    }
    if !fly {
        let l = if heron { -24.0 } else { -12.0 };
        c.begin();
        c.move_to(-5.0, l);
        c.line_to(-5.0, -1.0);
        c.line_to(2.0, 0.0);
        c.move_to(7.0, l);
        c.line_to(7.0, -1.0);
        c.line_to(14.0, 0.0);
        c.stroke(3.4, LEG, true);
    }
    let by = if heron { -46.0 } else if kiwi { -32.0 } else { -38.0 };
    if fly {
        c.save();
        c.translate(-2.0, by - 10.0);
        c.scale(1.0, (t * 15.0 + id).sin());
        c.poly(&[(-16.0, 0.0), (-34.0, -44.0), (-10.0, -56.0), (14.0, -2.0)], a.d);
        c.restore();
    }
    // body with a shaded underside
    c.save();
    c.begin();
    if kiwi {
        c.ellipse_path(-2.0, by - br * 0.3, 36.0, 28.0 + br * 0.5, -0.08);
    } else {
        c.ellipse_path(0.0, by - br * 0.3, 30.0, 32.0 + br * 0.5, -0.22);
    }
    c.fill(a.c);
    c.begin();
    if kiwi {
        c.ellipse_path(-2.0, by - br * 0.3, 36.0, 28.0 + br * 0.5, -0.08);
    } else {
        c.ellipse_path(0.0, by - br * 0.3, 30.0, 32.0 + br * 0.5, -0.22);
    }
    c.clip();
    c.ell_r(-12.0, by + 20.0, 36.0, 22.0, a.d, -0.25);
    if !kiwi {
        c.ell_r(17.0, by + 7.0, 19.0, 25.0, a.b, -0.2);
    } else {
        // a kiwi's feathers: a few soft strokes, no bib
        for k in 0..4 {
            let kx = -24.0 + k as f32 * 12.0;
            c.line(&[(kx, by - 14.0), (kx - 5.0, by - 4.0)], 2.0, a.d, true);
        }
    }
    c.restore();
    // head
    let hxp = 12.0 + peck * 0.5 + if kiwi { 10.0 } else { 0.0 };
    let hy = (if heron { -92.0 } else if kiwi { -52.0 } else { -74.0 }) - br + peck + up;
    let hxx = hxp;
    if heron {
        c.begin();
        c.move_to(8.0, by - 12.0);
        c.quad_to(20.0, by - 30.0, hxx, hy);
        c.stroke(17.0, a.c, true);
    }
    match kind {
        Kind::Rook => c.poly(&[(hxx - 14.0, hy - 14.0), (hxx - 32.0, hy - 20.0), (hxx - 20.0, hy - 6.0)], a.d),
        Kind::Owl => {
            c.poly(&[(hxx - 20.0, hy - 8.0), (hxx - 19.0, hy - 32.0), (hxx - 3.0, hy - 19.0)], a.c);
            c.poly(&[(hxx + 20.0, hy - 8.0), (hxx + 19.0, hy - 32.0), (hxx + 3.0, hy - 19.0)], a.d);
        }
        Kind::Chick => {
            c.begin();
            c.move_to(hxx, hy - 20.0);
            c.quad_to(hxx - 9.0, hy - 34.0, hxx - 1.0, hy - 34.0);
            c.move_to(hxx + 2.0, hy - 20.0);
            c.quad_to(hxx + 12.0, hy - 32.0, hxx + 6.0, hy - 37.0);
            c.stroke(3.0, a.d, false);
        }
        Kind::Heron => {
            c.begin();
            c.move_to(hxx - 8.0, hy - 12.0);
            c.quad_to(hxx - 26.0, hy - 20.0, hxx - 36.0, hy - 8.0);
            c.stroke(3.5, a.d, false);
        }
        Kind::Parrot => c.poly(&[(hxx - 10.0, hy - 18.0), (hxx - 20.0, hy - 34.0), (hxx + 2.0, hy - 24.0), (hxx + 2.0, hy - 36.0), (hxx + 12.0, hy - 17.0)], a.d),
        // Crest: three swept feathers, a cardinal's crest
        Kind::Crest => {
            c.poly(&[(hxx - 14.0, hy - 14.0), (hxx - 30.0, hy - 40.0), (hxx - 4.0, hy - 21.0)], a.d);
            c.poly(&[(hxx - 6.0, hy - 19.0), (hxx - 14.0, hy - 46.0), (hxx + 6.0, hy - 22.0)], a.d);
            c.poly(&[(hxx + 2.0, hy - 21.0), (hxx + 4.0, hy - 40.0), (hxx + 13.0, hy - 18.0)], mix(a.c, a.d, 0.5));
        }
        _ => {}
    }
    let hr = if heron { 17.0 } else if kiwi { 17.0 } else { 23.0 };
    let m = if act == Act::Talk { (t * 9.0).sin().abs() * 5.0 } else { 0.0 };
    let beak = |c: &mut Canvas| match kind {
        Kind::Puffin => {
            c.poly(&[(hxx + 14.0, hy - 11.0), (hxx + 36.0, hy - 2.0), (hxx + 15.0, hy + 4.0)], hx(0xf0672b));
            c.poly(&[(hxx + 15.0, hy + 3.0), (hxx + 34.0, hy + 1.0 + m), (hxx + 15.0, hy + 12.0 + m)], hx(0xc9441b));
            c.poly(&[(hxx + 18.0, hy - 9.0), (hxx + 23.0, hy - 7.0), (hxx + 22.0, hy + 8.0), (hxx + 18.0, hy + 10.0)], hx(0xffd15c));
        }
        Kind::Heron => {
            c.poly(&[(hxx + 10.0, hy - 6.0), (hxx + 50.0, hy + 2.0), (hxx + 10.0, hy + 4.0)], hx(0xefb13c));
            c.poly(&[(hxx + 10.0, hy + 3.0), (hxx + 46.0, hy + 3.0 + m), (hxx + 10.0, hy + 9.0)], hx(0xc98a1e));
        }
        Kind::Parrot => {
            c.begin();
            c.move_to(hxx + 14.0, hy - 12.0);
            c.quad_to(hxx + 40.0, hy - 10.0, hxx + 32.0, hy + 14.0);
            c.quad_to(hxx + 27.0, hy + 5.0, hxx + 14.0, hy + 6.0);
            c.fill(hx(0x39343a));
        }
        Kind::Owl => c.poly(&[(hxx - 1.0, hy + 1.0), (hxx + 13.0, hy + 1.0), (hxx + 7.0, hy + 13.0 + m)], hx(0xefa92f)),
        // Kiwi: the long, thin, gently curved bill, down to the ground
        Kind::Kiwi => {
            c.begin();
            c.move_to(hxx + 12.0, hy - 3.0);
            c.quad_to(hxx + 34.0, hy + 4.0, hxx + 46.0, hy + 30.0 + m * 0.4);
            c.stroke(4.6, hx(0xd9a45a), true);
        }
        _ => {
            c.poly(&[(hxx + 16.0, hy - 7.0), (hxx + 39.0, hy + 1.0), (hxx + 16.0, hy + 4.0)], hx(0xf2b134));
            c.poly(&[(hxx + 16.0, hy + 3.0), (hxx + 34.0, hy + 3.0 + m), (hxx + 15.0, hy + 9.0)], hx(0xcf8a1c));
        }
    };
    if kind != Kind::Owl {
        beak(c);
    }
    c.save();
    c.begin();
    c.ellipse_path(hxx, hy, hr, hr, 0.0);
    c.fill(a.c);
    c.begin();
    c.ellipse_path(hxx, hy, hr, hr, 0.0);
    c.clip();
    if kind == Kind::Puffin {
        c.ell(hxx + 7.0, hy + 3.0, 17.0, 17.0, hx(0xf4f2ee));
    } else if kind == Kind::Crest {
        // the dark mask around the beak
        c.ell(hxx + 14.0, hy + 2.0, 13.0, 11.0, a.d);
        c.ell(hxx - 12.0, hy + 16.0, 22.0, 14.0, a.d);
    } else {
        c.ell(hxx - 12.0, hy + 16.0, 22.0, 14.0, a.d);
    }
    c.restore();
    let eye = |c: &mut Canvas, ex: f32, r: f32| {
        if blink {
            c.begin();
            c.arc(ex, hy - 4.0, r * 0.7, 0.2, PI - 0.2);
            c.stroke(2.6, INK, false);
        } else {
            c.ell(ex, hy - 4.0, r, r, Color32::WHITE);
            let l = if act == Act::Think { -2.4 } else { peck * 0.35 };
            c.ell(ex + 1.7, hy - 4.0 + l, r * 0.56, r * 0.56, INK);
            c.ell(ex + 3.0, hy - 6.0 + l, r * 0.18, r * 0.18, Color32::WHITE);
        }
    };
    if kind == Kind::Owl {
        eye(c, hxx - 4.0, 9.5);
        eye(c, hxx + 14.0, 8.5);
        beak(c);
    } else {
        eye(c, hxx + 6.0, if heron { 5.6 } else if kiwi { 4.6 } else { 7.4 });
    }
    // wing (a kiwi's is too small to see)
    if !kiwi {
        c.save();
        c.translate(-6.0, by - 8.0);
        if fly {
            c.scale(1.0, (t * 15.0 + id).sin());
            c.poly(&[(-14.0, 0.0), (-26.0, -54.0), (2.0, -62.0), (18.0, 2.0)], mix(a.c, Color32::WHITE, 0.14));
        } else {
            let r = match act {
                Act::Ask => -2.25 + (t * 7.0).sin() * 0.28,
                Act::Work => 0.28 + (t * 6.0 + id).sin() * 0.07,
                _ => 0.28,
            };
            c.rotate(r);
            c.begin();
            c.move_to(-12.0, -6.0);
            c.quad_to(12.0, -10.0, 11.0, 14.0);
            c.quad_to(4.0, 34.0, -16.0, 34.0);
            c.quad_to(-22.0, 12.0, -12.0, -6.0);
            c.fill(mix(a.c, a.d, 0.55));
        }
        c.restore();
    }
    if o.letter {
        c.save();
        c.translate(hxx + 30.0, hy + 8.0);
        c.rotate(0.1);
        c.bx(-3.0, 0.0, 25.0, 17.0, 2.0, Color32::WHITE);
        c.line(&[(-2.0, 1.0), (9.5, 10.0), (21.0, 1.0)], 1.5, hx(0xb8b3aa), false);
        c.restore();
    }
    c.restore();
}

/// Three z's drifting up from a resting bird.
pub fn zzz(c: &mut Canvas, x: f32, y: f32, t: f32, f: Color32) {
    let a0 = c.alpha();
    for i in 0..3 {
        let p = (t * 0.22 + i as f32 / 3.0).rem_euclid(1.0);
        c.set_alpha(a0 * (p * PI).sin() * 0.8);
        let sz = (10.0 + p * 9.0) * 0.62;
        let (zx, zy) = (x + p * 18.0 + (p * 6.0).sin() * 4.0, y - p * 34.0);
        c.line(&[(zx, zy - sz), (zx + sz * 0.8, zy - sz), (zx, zy), (zx + sz * 0.8, zy)], 1.6 + p, f, true);
    }
    c.set_alpha(a0);
}

/// The orange balloon over a bird that needs the person.
pub fn call(c: &mut Canvas, x: f32, y: f32, t: f32) {
    let b = (t * 4.0).sin() * 3.0;
    c.save();
    c.translate(x, y + b);
    c.bx(-16.0, -34.0, 32.0, 30.0, 10.0, crate::canvas::hx(0xf26a1b));
    c.poly(&[(-6.0, -6.0), (0.0, 4.0), (6.0, -6.0)], crate::canvas::hx(0xf26a1b));
    c.bx(-2.2, -28.0, 4.4, 12.0, 2.0, Color32::WHITE);
    c.ell(0.0, -11.5, 2.6, 2.6, Color32::WHITE);
    c.restore();
}

/// The call over a bird that needs the person: a loop instead of the "!"
/// when its job was paused for going in circles.
pub fn call_for(c: &mut Canvas, x: f32, y: f32, t: f32, stuck: bool) {
    if !stuck {
        return call(c, x, y, t);
    }
    let b = (t * 4.0).sin() * 3.0;
    c.save();
    c.translate(x, y + b);
    c.bx(-16.0, -34.0, 32.0, 30.0, 10.0, crate::canvas::hx(0xf26a1b));
    c.poly(&[(-6.0, -6.0), (0.0, 4.0), (6.0, -6.0)], crate::canvas::hx(0xf26a1b));
    // a circle chasing its own tail, turning slowly
    let (cx, cy, rr) = (0.0, -19.0, 7.5);
    let spin = t * 1.6;
    let pts: Vec<(f32, f32)> = (0..=20).map(|k| {
        let a = spin + k as f32 / 20.0 * std::f32::consts::TAU * 0.8;
        (cx + a.cos() * rr, cy + a.sin() * rr)
    }).collect();
    c.line(&pts, 2.4, Color32::WHITE, false);
    let end = spin + std::f32::consts::TAU * 0.8;
    let (ex, ey) = (cx + end.cos() * rr, cy + end.sin() * rr);
    let (tx, ty) = (-end.sin(), end.cos());
    let (nx, ny) = (end.cos(), end.sin());
    c.poly(&[(ex + tx * 4.5, ey + ty * 4.5), (ex + nx * 3.5, ey + ny * 3.5), (ex - nx * 3.5, ey - ny * 3.5)], Color32::WHITE);
    c.restore();
}

/// A paper plane: one message between two agents.
pub fn plane(c: &mut Canvas, x: f32, y: f32, r: f32, s: f32) {
    c.save();
    c.translate(x, y);
    c.rotate(r);
    c.scale(s, s);
    c.poly(&[(16.0, 0.0), (-14.0, -10.0), (-7.0, 0.0)], Color32::WHITE);
    c.poly(&[(16.0, 0.0), (-14.0, 10.0), (-7.0, 0.0)], hx(0xcfd6da));
    c.restore();
}

/// A round face: the bird's head and shoulders in a circle, as the mockup's
/// `drawFace` (a 96-unit canvas, the bird at 1.14 scale).
pub fn face(c: &mut Canvas, cx: f32, cy: f32, d: f32, kind: Kind, a: Plumage, act: Act, t: f32, id: f32) {
    let k = d / 96.0;
    c.save();
    c.translate(cx - d / 2.0, cy - d / 2.0);
    c.scale(k, k);
    c.begin();
    c.ellipse_path(48.0, 48.0, 48.0, 48.0, 0.0);
    c.clip();
    c.rect(0.0, 0.0, 96.0, 96.0, mix(a.b, Color32::WHITE, 0.25));
    let (bx, by) = match kind {
        Kind::Heron => (28.0, 150.0),
        Kind::Kiwi => (18.0, 110.0),
        _ => (35.0, 133.0),
    };
    bird(c, bx, by, 1.14, kind, a, Opts { t, id, act, dir: 1.0, ..Default::default() });
    c.restore();
    let _ = TAU;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_and_colour_draws_a_whole_bird() {
        for k in Kind::ALL {
            for i in 0..12 {
                let mut c = Canvas::new();
                bird(&mut c, 100.0, 200.0, 1.0, k, plumage(i), Opts::default());
                assert!(c.shapes.len() > 8, "{k:?} {i}: {} shapes", c.shapes.len());
                // it stands on its feet: everything above y = 200, within a bird's height
                let r = c.shapes.iter().map(|s| s.visual_bounding_rect()).fold(egui::Rect::NOTHING, |a, b| a.union(b));
                assert!(r.bottom() <= 202.0 && r.top() >= 60.0, "{k:?}: {r:?}");
            }
        }
    }

    #[test]
    fn a_left_facing_bird_mirrors_a_right_facing_one() {
        let draw = |dir| {
            let mut c = Canvas::new();
            bird(&mut c, 100.0, 200.0, 1.0, Kind::Rook, plumage(0), Opts { dir, ..Default::default() });
            c.shapes.iter().map(|s| s.visual_bounding_rect()).fold(egui::Rect::NOTHING, |a, b| a.union(b))
        };
        let (r, l) = (draw(1.0), draw(-1.0));
        assert!((r.right() - 100.0 - (100.0 - l.left())).abs() < 1.0, "{r:?} {l:?}");
    }
}
