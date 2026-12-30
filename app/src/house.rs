//! The house: rooms, the facade and the scene behind each screen. A port of
//! the mockup's house.js, line for line where it draws, with one rule added:
//! everything that moves shows something true. A bird works only while its
//! agent runs, sleeps when it rests, raises its wing when it needs the
//! person; stacks of paper, checks and blocks show real finished jobs, and
//! nothing when there are none; the smoke counts who is working; a paper
//! plane is a real message between two agents; the moon in the night shift
//! crosses the sky with the shift's own clock.

use crate::activity::{Doing, Moment};
use crate::birds::{self, Act, Kind, Opts, Plumage};
use crate::canvas::{hx, layer, lerp, mix, rnd, ease, Canvas, PI};
use egui::{Color32, Rect};

/// Day and evening mixed: 0 is day, 1 is evening (the mockup's `M`).
fn m(day: u32, eve: u32, nq: f32) -> Color32 {
    mix(hx(day), hx(eve), nq)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pat {
    Stripe,
    Dot,
    Diamond,
    Tile,
    Plain,
}

/// The nine kinds of room: key, name, wallpaper by day and by evening, pattern.
pub const PLACES: [(&str, &str, u32, u32, Pat); 9] = [
    ("desk", "Writing room", 0xf5c344, 0xc98a2c, Pat::Stripe),
    ("library", "Library", 0x3f9c8f, 0x2d7a74, Pat::Dot),
    ("study", "Checking room", 0xef7f73, 0xb9525c, Pat::Diamond),
    ("workshop", "Workshop", 0x6fa8dc, 0x3f6fae, Pat::Stripe),
    ("lounge", "Reading room", 0x8fbf5a, 0x5f8f48, Pat::Dot),
    ("kitchen", "Kitchen", 0xf7a072, 0xa85a48, Pat::Tile),
    ("attic", "Planning room", 0xb99be0, 0x6a5599, Pat::Dot),
    ("post", "Post room", 0xe9d9a8, 0xa08a5c, Pat::Stripe),
    ("studio", "Studio", 0xf4b6c6, 0xa8607a, Pat::Plain),
];

pub const DESK: usize = 0;
pub const LIBRARY: usize = 1;
pub const STUDY: usize = 2;
pub const WORKSHOP: usize = 3;
pub const LOUNGE: usize = 4;
pub const KITCHEN: usize = 5;
pub const ATTIC: usize = 6;
pub const POST: usize = 7;
pub const STUDIO: usize = 8;

pub fn place_index(key: &str) -> Option<usize> {
    PLACES.iter().position(|p| p.0 == key)
}

/// A first guess at an agent's room from the words of its role. The person
/// can change it in About; this only decides where an existing agent moves in.
pub fn guess_place(role: &str, i: usize) -> usize {
    let r = role.to_lowercase();
    let has = |ws: &[&str]| ws.iter().any(|w| r.contains(w));
    if has(&["design", "draw", "art", "image", "brand", "banner", "logo", "illustrat", "visual"]) {
        STUDIO
    } else if has(&["review", "check", "test", "qa", "audit", "verif", "proofread", "edit"]) {
        STUDY
    } else if has(&["build", "code", "develop", "engineer", "program", "debug", "fix", "devops", "script"]) {
        WORKSHOP
    } else if has(&["research", "search", "compare", "analys", "find", "investig", "data"]) {
        LIBRARY
    } else if has(&["mail", "repl", "outreach", "sales", "support", "inbox", "customer", "lead"]) {
        POST
    } else if has(&["plan", "manag", "schedul", "coordinat", "organis", "organiz", "project"]) {
        ATTIC
    } else if has(&["write", "writer", "copy", "blog", "content", "draft", "author", "story"]) {
        DESK
    } else if has(&["read", "doc", "summar", "learn", "study", "note"]) {
        LOUNGE
    } else if has(&["help", "assist", "tidy", "admin", "chore", "house", "ops", "errand"]) {
        KITCHEN
    } else {
        [DESK, LIBRARY, STUDY, WORKSHOP, LOUNGE, KITCHEN, ATTIC, POST, STUDIO][i % 9]
    }
}

/// One agent, as the house draws it.
#[derive(Clone, Debug)]
pub struct Resident {
    pub name: String,
    pub kind: Kind,
    pub plum: Plumage,
    /// The agent's seed and colour: what its 3D bird is made from.
    pub seed: u64,
    pub palette: usize,
    pub place: usize,
    pub act: Act,
    /// Real progress: finished jobs out of the jobs in hand. None when there
    /// is nothing to count, and then nothing is drawn for it.
    pub done: Option<f32>,
    /// A stable number per agent, so birds don't move in step.
    pub id: f32,
    /// Paused by the person: in bed, and its tag says so.
    pub paused: bool,
    /// What it is really doing, its shelf and its moment.
    pub life: Life,
}

/// The true detail of an agent's day, as its room shows it.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Life {
    /// From its engine's events while a run is going; None otherwise.
    pub doing: Option<crate::activity::Doing>,
    /// Jobs it has finished (the shelf fills with them).
    pub shelf: u32,
    /// A job just finished or failed, and how far through the moment.
    pub moment: Option<(crate::activity::Moment, f32)>,
    /// It has a finished answer to open: papers wait in its tray.
    pub tray: bool,
    /// It has its own browser: its window opens onto it.
    pub web: bool,
    /// Its job was paused for going in circles: its call shows a loop.
    pub stuck: bool,
}

/// Where a room's window is drawn, as parts of the room (left, top, width;
/// the height is always 0.32). Rooms without one get a round window when the
/// agent has a browser.
pub fn window_of(place: usize) -> Option<(f32, f32, f32)> {
    match place % 9 {
        DESK => Some((0.45, 0.13, 0.2)),
        STUDY => Some((0.46, 0.12, 0.18)),
        LOUNGE => Some((0.62, 0.10, 0.24)),
        8 => Some((0.44, 0.10, 0.16)),
        _ => None,
    }
}

/// The things in a room that open something: the shelf of finished jobs,
/// the tray of results and the window onto its browser. In the room's own
/// coordinates (`w` by `h`, from its top left).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spots {
    pub shelf: Option<Rect>,
    pub tray: Option<Rect>,
    pub window: Option<Rect>,
}

pub fn spots(r: &Resident, w: f32, h: f32) -> Spots {
    let u = (h / 190.0).max(0.6);
    let f = h * 0.895;
    let shelf = (r.life.shelf > 0).then(|| {
        let sw = (w * 0.30).min(h * 0.55);
        Rect::from_min_size(egui::pos2(w * 0.05, h * 0.20 - 17.0 * u), egui::vec2(sw, 47.0 * u))
    });
    let tray = r.life.tray.then(|| {
        let tw = (h * 0.16).max(28.0);
        Rect::from_min_size(egui::pos2(w * 0.86 - tw * 0.5, f - tw * 0.55), egui::vec2(tw, tw * 0.6))
    });
    let window = r.life.web.then(|| match window_of(r.place) {
        Some((a, b, s)) => Rect::from_min_size(egui::pos2(w * a - 4.0 * u, h * b - 4.0 * u), egui::vec2(w * s + 8.0 * u, h * 0.32 + 8.0 * u)),
        None => {
            let rr = h * 0.075;
            Rect::from_center_size(egui::pos2(w * 0.86, h * 0.16), egui::vec2(rr * 2.0, rr * 2.0))
        }
    });
    Spots { shelf, tray, window }
}

/// A message on its way from one agent to another: indexes into the
/// residents, and how far it has flown (0 to 1).
#[derive(Clone, Copy, Debug)]
pub struct Letter {
    pub from: usize,
    pub to: usize,
    pub p: f32,
}

/// Where something clickable was drawn: its rect and which resident.
pub type Hit = (Rect, usize);

const INKS: [u32; 5] = [0xe8654a, 0xf5c344, 0xfff3da, 0x28566b, 0x8fbf5a];

// ------------------------------------------------------------ one room

/// The still part of a room: wallpaper, floor and furniture.
pub fn room_paint(k: &mut Canvas, place: usize, x: f32, y: f32, w: f32, h: f32, nq: f32) {
    let (_, _, day, eve, pat) = PLACES[place % 9];
    let wp = mix(hx(day), hx(eve), nq);
    let dk = mix(wp, hx(0x1a1024), 0.12);
    let f = y + h * 0.895;
    let wd = m(0x7d4a2e, 0x54302f, nq);
    let wl = m(0xb57546, 0x7d4a3f, nq);
    let u = (h / 190.0).max(1.0);
    k.save();
    k.begin();
    k.rect_path(x, y, w, h);
    k.clip();
    k.rect(x, y, w, h, wp);
    match pat {
        Pat::Stripe => {
            let mut q = 0.0;
            while q < w {
                k.rect(x + q, y, 8.0 * u, h, dk);
                q += 24.0 * u;
            }
        }
        Pat::Dot => {
            let mut a = 0.0;
            while a < w {
                let (mut b, mut r) = (0.0, 0);
                while b < h {
                    k.ell(x + a + (r % 2) as f32 * 13.0 * u, y + b, 3.2 * u, 3.2 * u, dk);
                    b += 24.0 * u;
                    r += 1;
                }
                a += 26.0 * u;
            }
        }
        Pat::Diamond => {
            let mut a = 0.0;
            while a < w + 30.0 * u {
                let mut b = 0.0;
                while b < h {
                    k.poly(&[(x + a, y + b), (x + a + 7.0 * u, y + b + 9.0 * u), (x + a, y + b + 18.0 * u), (x + a - 7.0 * u, y + b + 9.0 * u)], dk);
                    b += 26.0 * u;
                }
                a += 30.0 * u;
            }
        }
        Pat::Tile => {
            k.rect(x, y + h * 0.42, w, h * 0.5, mix(wp, Color32::WHITE, 0.5));
            let mut q = 0.0;
            while q < w {
                k.rect(x + q, y + h * 0.42, 1.6 * u, h * 0.5, wp);
                q += 20.0 * u;
            }
            let mut q = 0.0;
            while q < h * 0.5 {
                k.rect(x, y + h * 0.42 + q, w, 1.6 * u, wp);
                q += 20.0 * u;
            }
        }
        Pat::Plain => {}
    }
    k.rect(x, f, w, h, m(0xa5673f, 0x6d4136, nq));
    let mut q = 0.0;
    while q < w {
        k.rect(x + q, f, 2.0 * u, h, m(0x8d5432, 0x59332f, nq));
        q += 36.0 * u;
    }
    k.rect(x, y + h * 0.867, w, h * 0.03, mix(wp, Color32::WHITE, 0.55));
    let xx = |q: f32| x + w * q;
    let bx = |k: &mut Canvas, a: f32, b: f32, c: f32, d: f32, r: f32, s: Color32| k.bx(x + w * a, y + h * b, w * c, h * d, r * u, s);
    let win = |k: &mut Canvas, a: f32, b: f32, s: f32| {
        k.bx(xx(a) - 4.0 * u, y + h * b - 4.0 * u, w * s + 8.0 * u, h * 0.32 + 8.0 * u, 4.0 * u, Color32::WHITE);
        k.bx(xx(a), y + h * b, w * s, h * 0.32, 2.0 * u, m(0xa9e2ee, 0x173f48, nq));
        k.rect(xx(a) + w * s / 2.0 - 1.5 * u, y + h * b, 3.0 * u, h * 0.32, Color32::WHITE);
        k.rect(xx(a), y + h * (b + 0.15), w * s, 3.0 * u, Color32::WHITE);
    };
    let table = |k: &mut Canvas, a: f32, s: f32, hh: f32| {
        k.bx(xx(a), f - h * hh, w * s, 7.0 * u, 2.0 * u, wl);
        k.rect(xx(a) + 6.0 * u, f - h * (hh - 0.03), 5.0 * u, h * (hh - 0.03), wd);
        k.rect(xx(a + s) - 11.0 * u, f - h * (hh - 0.03), 5.0 * u, h * (hh - 0.03), wd);
    };
    let lamp = |k: &mut Canvas, a: f32, b: f32| {
        k.bx(xx(a) - 1.5 * u, y, 3.0 * u, h * b, 0.0, wd);
        k.poly(&[(xx(a) - 8.0 * u, y + h * b), (xx(a) + 8.0 * u, y + h * b), (xx(a) + 20.0 * u, y + h * (b + 0.09)), (xx(a) - 20.0 * u, y + h * (b + 0.09))], m(0xfff3da, 0xffd87a, nq));
    };
    match place % 9 {
        DESK => {
            win(k, 0.45, 0.13, 0.2);
            table(k, 0.58, 0.36, 0.27);
            bx(k, 0.72, 0.475, 0.15, 0.15, 3.0, hx(0x2b3345));
            bx(k, 0.735, 0.49, 0.12, 0.11, 1.0, Color32::WHITE);
            lamp(k, 0.79, 0.14);
        }
        LIBRARY => {
            for r in 0..4 {
                let rf = r as f32;
                bx(k, 0.56, 0.12 + rf * 0.19, 0.42, 0.022, 1.0, wd);
                for b in 0..9 {
                    let bf = b as f32;
                    let bh = 0.10 + rnd(bf + rf * 9.0) * 0.045;
                    let ink = INKS[(rnd(bf * 3.0 + rf) * 5.0).floor() as usize % 5];
                    bx(k, 0.575 + bf * 0.043, 0.12 + rf * 0.19 - bh, 0.034, bh, 1.0, hx(ink));
                }
            }
            k.begin();
            k.move_to(xx(0.60), f);
            k.line_to(xx(0.72), y + h * 0.1);
            k.move_to(xx(0.72), f);
            k.line_to(xx(0.82), y + h * 0.1);
            for q in 1..7 {
                let qf = q as f32;
                k.move_to(xx(0.60 + qf * 0.017), f - h * 0.112 * qf);
                k.line_to(xx(0.72 + qf * 0.014), f - h * 0.112 * qf);
            }
            k.stroke(5.0 * u, wl, false);
        }
        STUDY => {
            win(k, 0.46, 0.12, 0.18);
            table(k, 0.58, 0.36, 0.27);
            k.ell_r(xx(0.9), f - h * 0.37, 10.0 * u, 15.0 * u, hx(0x2f8a53), 0.4);
            k.ell_r(xx(0.86), f - h * 0.39, 9.0 * u, 14.0 * u, hx(0x57b157), -0.5);
            bx(k, 0.85, 0.565, 0.07, 0.062, 2.0, Color32::WHITE);
            lamp(k, 0.80, 0.12);
        }
        WORKSHOP => {
            // a pegboard with the tools hung on it, each one its own shape
            bx(k, 0.50, 0.12, 0.42, 0.30, 3.0, wl);
            let hole = mix(wl, hx(0x2a1606), 0.35);
            for a in 0..8 {
                for b in 0..5 {
                    k.ell(xx(0.53 + a as f32 * 0.05), y + h * (0.15 + b as f32 * 0.06), 1.3 * u, 1.3 * u, hole);
                }
            }
            let steel = m(0xd7dde4, 0x9aa3ad, nq);
            // hammer: a wooden handle and a steel head
            k.save();
            k.translate(xx(0.58), y + h * 0.27);
            k.rotate(0.12);
            k.bx(-2.2 * u, -14.0 * u, 4.4 * u, 30.0 * u, 1.5 * u, m(0xe0a96d, 0xa8794f, nq));
            k.bx(-9.0 * u, -19.0 * u, 18.0 * u, 7.0 * u, 1.5 * u, steel);
            k.restore();
            // wrench: a long handle with an open jaw
            k.save();
            k.translate(xx(0.68), y + h * 0.27);
            k.rotate(-0.15);
            k.bx(-2.0 * u, -12.0 * u, 4.0 * u, 28.0 * u, 2.0 * u, steel);
            k.ell(0.0, -15.0 * u, 6.5 * u, 6.5 * u, steel);
            k.bx(-2.0 * u, -23.0 * u, 4.0 * u, 8.0 * u, 0.0, wl);
            k.restore();
            // screwdriver
            k.bx(xx(0.745), y + h * 0.17, 5.0 * u, 12.0 * u, 2.0 * u, hx(0xe8654a));
            k.rect(xx(0.745) + 1.6 * u, y + h * 0.17 + 12.0 * u, 1.8 * u, 16.0 * u, steel);
            // a roll of tape
            k.ell(xx(0.84), y + h * 0.27, 13.0 * u, 13.0 * u, hx(0xf5c344));
            k.ell(xx(0.84), y + h * 0.27, 5.0 * u, 5.0 * u, wl);
            // a lamp hung over the bench
            k.rect(xx(0.30), y, 1.5 * u, h * 0.16, wd);
            k.poly(&[(xx(0.30) - 14.0 * u, y + h * 0.16 + 12.0 * u), (xx(0.30) + 15.5 * u, y + h * 0.16 + 12.0 * u), (xx(0.30) + 7.0 * u, y + h * 0.16), (xx(0.30) - 5.5 * u, y + h * 0.16)], m(0x2f8a86, 0x205f62, nq));
            k.ell(xx(0.30) + 0.75 * u, y + h * 0.16 + 12.0 * u, 6.0 * u, 2.5 * u, m(0xfff3da, 0xffd87a, nq));
            table(k, 0.54, 0.42, 0.27);
            // a red toolbox on the bench, with its handle and catch
            bx(k, 0.62, 0.555, 0.2, 0.07, 3.0, hx(0xe8654a));
            bx(k, 0.62, 0.555, 0.2, 0.018, 2.0, hx(0xc94c37));
            k.begin();
            k.arc(xx(0.72), y + h * 0.555, w * 0.04, PI, 2.0 * PI);
            k.stroke(2.5 * u, hx(0x3c4a66), false);
            bx(k, 0.71, 0.585, 0.02, 0.02, 1.0, hx(0xf5c344));
        }
        LOUNGE => {
            win(k, 0.62, 0.10, 0.24);
            bx(k, 0.62, 0.595, 0.28, 0.24, 14.0, hx(0xe8654a));
            bx(k, 0.58, 0.71, 0.36, 0.16, 9.0, hx(0xc94c37));
            k.ell(xx(0.42), f + 2.0 * u, w * 0.30, 6.0 * u, hx(0xfff3da));
            k.bx(xx(0.955), y + h * 0.38, 3.0 * u, h * 0.51, 1.0, wd);
            k.poly(&[(xx(0.925), y + h * 0.38), (xx(0.99), y + h * 0.38), (xx(0.978), y + h * 0.28), (xx(0.94), y + h * 0.28)], m(0xfff3da, 0xffd87a, nq));
        }
        KITCHEN => {
            bx(k, 0.52, 0.12, 0.44, 0.022, 1.0, wd);
            let hs = [0.09, 0.07, 0.1, 0.06, 0.09];
            for (i, a) in [0.55, 0.63, 0.71, 0.80, 0.88].iter().enumerate() {
                bx(k, *a, 0.12 - hs[i], 0.05, hs[i], 2.0, hx(INKS[i]));
            }
            bx(k, 0.52, 0.56, 0.46, 0.04, 2.0, m(0xfff8ea, 0xd9b99a, nq));
            bx(k, 0.53, 0.60, 0.44, 0.29, 3.0, m(0x2f8a86, 0x205f62, nq));
            bx(k, 0.56, 0.65, 0.17, 0.18, 3.0, m(0x1f6e6c, 0x174a50, nq));
            bx(k, 0.78, 0.65, 0.16, 0.18, 3.0, m(0x1f6e6c, 0x174a50, nq));
            bx(k, 0.62, 0.46, 0.11, 0.10, 7.0, hx(0xe8654a));
            k.ell(xx(0.75), y + h * 0.49, 5.0 * u, 3.0 * u, hx(0xe8654a));
        }
        ATTIC => {
            bx(k, 0.48, 0.10, 0.46, 0.42, 3.0, Color32::WHITE);
            let co = [0xe8654a, 0xf5c344, 0x6fa8dc, 0x8fbf5a];
            for r in 0..4 {
                for q in 0..5 {
                    let on = rnd((r * 5 + q + 3) as f32) > 0.55;
                    bx(k, 0.50 + q as f32 * 0.086, 0.13 + r as f32 * 0.093, 0.07, 0.07, 1.0, if on { hx(co[(r + q) % 4]) } else { hx(0xeee7f7) });
                }
            }
            table(k, 0.62, 0.32, 0.24);
        }
        POST => {
            bx(k, 0.52, 0.10, 0.44, 0.50, 3.0, wd);
            for r in 0..4 {
                for q in 0..5 {
                    let (rf, qf) = (r as f32, q as f32);
                    bx(k, 0.535 + qf * 0.084, 0.125 + rf * 0.118, 0.075, 0.10, 1.0, m(0xc98d58, 0x7d4a3f, nq));
                    if rnd(rf * 7.0 + qf) > 0.35 {
                        bx(k, 0.545 + qf * 0.084, 0.165 + rf * 0.118, 0.055, 0.055, 1.0, hx([0xffffff, 0xffd9c7, 0xd6ecf7][(r + q) % 3]));
                    }
                }
            }
            table(k, 0.54, 0.40, 0.2);
        }
        _ => {
            win(k, 0.44, 0.10, 0.16);
            k.begin();
            k.move_to(xx(0.70), f);
            k.line_to(xx(0.78), y + h * 0.14);
            k.line_to(xx(0.90), f);
            k.move_to(xx(0.79), y + h * 0.2);
            k.line_to(xx(0.80), f);
            k.stroke(5.0 * u, wd, false);
            bx(k, 0.66, 0.22, 0.27, 0.38, 2.0, Color32::WHITE);
            bx(k, 0.65, 0.60, 0.29, 0.025, 1.0, wl);
        }
    }
    k.restore();
}

/// The moving part of a room, only while its agent is awake. What stacks
/// up (paper, checks, blocks, letters, paint) is the agent's real progress.
fn room_live(c: &mut Canvas, place: usize, x: f32, y: f32, w: f32, h: f32, t: f32, done: Option<f32>, act: Act) {
    if act == Act::Rest {
        return;
    }
    let f = y + h * 0.895;
    let u = (h / 190.0).max(1.0);
    let xx = |q: f32| x + w * q;
    let working = act == Act::Work;
    match place % 9 {
        DESK => {
            if let Some(d) = done {
                for q in 0..(d * 8.0).floor() as i32 {
                    c.bx(xx(0.60), f - h * 0.28 - (q as f32 * 4.0 + 3.0) * u, w * 0.09, 3.0 * u, 1.0, if q % 2 == 1 { hx(0xeadfca) } else { Color32::WHITE });
                }
            }
            if working {
                // lines being typed on the screen
                for q in 0..4 {
                    let cur = (t * 1.4).floor() as i32 % 4 == q;
                    let wq = w * 0.09 * if cur { (t * 1.4).fract() } else { 1.0 };
                    c.rect(xx(0.75), y + h * (0.51 + q as f32 * 0.022), wq, h * 0.012, hx(0x5a6b86));
                }
            }
        }
        LIBRARY => {
            if working {
                c.bx(xx(0.49), f - h * 0.36 + (t * 2.0).sin() * 2.0 * u, w * 0.07, h * 0.12, 2.0 * u, hx(INKS[(t * 0.5).floor() as usize % 4]));
            }
        }
        STUDY => {
            if let Some(d) = done {
                for q in 0..5 {
                    let qy = f - h * 0.28 - (q + 1) as f32 * 8.0 * u;
                    c.bx(xx(0.62), qy, w * 0.13, 6.0 * u, 1.0, Color32::WHITE);
                    if d * 5.0 > q as f32 {
                        c.bx(xx(0.715), qy + 1.0, w * 0.025, 4.0 * u, 1.0, hx(0x2f9a63));
                    }
                }
            }
        }
        WORKSHOP => {
            if let Some(d) = done {
                let s = (d * 5.0).floor() as i32 + 1;
                for q in 0..s {
                    c.bx(xx(0.84), f - h * 0.27 - (q + 1) as f32 * 9.0 * u, w * 0.09, 8.0 * u, 1.0, hx([0xf5c344, 0xfff3da, 0xe8654a][q as usize % 3]));
                }
            }
            if working {
                for q in 0..5 {
                    let qf = q as f32;
                    let p = (t * 2.0 + qf / 5.0).rem_euclid(1.0);
                    c.ell(xx(0.7) + (qf * 1.4).cos() * p * 26.0 * u, f - h * 0.36 - (qf * 0.7 + 0.4).sin() * p * 28.0 * u, 2.0 * u, 2.0 * u, hx(0xfff0a8));
                }
            }
        }
        LOUNGE => {
            if working {
                let o = (t * 0.9).sin().abs();
                c.bx(xx(0.47), f - h * 0.40, w * 0.06, h * 0.13, 1.0, Color32::WHITE);
                c.bx(xx(0.53), f - h * 0.40, w * 0.06 * o + 2.0, h * 0.13, 1.0, hx(0xf0e8d8));
            }
        }
        KITCHEN => {
            if working {
                let a0 = c.alpha();
                for q in 0..3 {
                    let p = (t * 0.35 + q as f32 / 3.0).rem_euclid(1.0);
                    c.set_alpha(a0 * (1.0 - p) * 0.7);
                    c.ell(xx(0.67) + (p * 6.0 + q as f32).sin() * 5.0 * u, y + h * (0.45 - p * 0.2), (4.0 + p * 8.0) * u, (3.0 + p * 7.0) * u, Color32::WHITE);
                }
                c.set_alpha(a0);
            }
        }
        ATTIC => {
            if working {
                let q = (t * 0.6).floor() as i32 % 5;
                let r = (t * 0.12).floor() as i32 % 4;
                c.begin();
                c.rect_path(xx(0.50 + q as f32 * 0.086), y + h * (0.13 + r as f32 * 0.093), w * 0.07, h * 0.07);
                c.stroke_closed(2.5 * u, hx(0x4f3d94));
            }
        }
        POST => {
            if let Some(d) = done {
                for q in 0..(d * 6.0).floor() as i32 + 1 {
                    c.bx(xx(0.60), f - h * 0.2 - (q + 1) as f32 * 5.0 * u, w * 0.13, 4.0 * u, 1.0, hx([0xffffff, 0xffd9c7, 0xd6ecf7][q as usize % 3]));
                }
            }
        }
        _ => {
            if let Some(d) = done {
                c.save();
                c.begin();
                c.rect_path(xx(0.67), y + h * 0.235, w * 0.25 * (d + 0.1).clamp(0.0, 1.0), h * 0.35);
                c.clip();
                c.rect(xx(0.67), y + h * 0.235, w * 0.25, h * 0.35, hx(0x8cd0ea));
                c.ell(xx(0.85), y + h * 0.31, 9.0 * u, 9.0 * u, hx(0xf5c344));
                c.ell(xx(0.72), y + h * 0.60, w * 0.12, h * 0.12, hx(0x8fbf5a));
                c.ell(xx(0.88), y + h * 0.62, w * 0.12, h * 0.13, hx(0x2f8a53));
                c.restore();
            }
        }
    }
}

/// A room with its agent in it: light or dark, the live part, the bird,
/// its bed when resting, and its balloon when it needs the person.
/// Returns where the bird stands.
pub fn occupied(c: &mut Canvas, r: &Resident, place: usize, x: f32, y: f32, w: f32, h: f32, t: f32, nq: f32, scale: f32, at: f32, letter: bool) -> f32 {
    let f = y + h * 0.905;
    // Resting by day is off duty, not asleep: awake in its own room doing
    // something calm. Bed is for the evening, and for a paused agent.
    let asleep = r.act == Act::Rest && (r.paused || nq > 0.5);
    let act = if r.act == Act::Rest && !asleep { Act::Idle } else { r.act };
    // off duty, small movements every few seconds with stillness between
    let t = if act == Act::Idle { (t / 1.5).floor() * 1.5 } else { t };
    c.save();
    c.begin();
    c.rect_path(x, y, w, h);
    c.clip();
    if act == Act::Rest {
        c.rect(x, y, w, h, crate::theme::rgba(20, 16, 44, (lerp(0.36, 0.58, nq) * 255.0) as u8));
    } else if nq > 0.02 && act != Act::Idle {
        c.radial_box(x, y, w, h, x + w * 0.72, y + h * 0.3, w * 0.62, crate::theme::rgba(255, 226, 140, (0.5 * nq * 255.0) as u8), Color32::TRANSPARENT);
    }
    room_live(c, place, x, y, w, h, t, r.done, act);
    // daylight through the window, falling down and to the right onto the
    // floor (the one light in the house comes from the upper left)
    if let Some((a, b, sw)) = window_of(place) {
        let a0 = c.alpha();
        c.set_alpha(a0 * 0.13 * (1.0 - nq));
        let (wx0, wx1, wy) = (x + w * a, x + w * (a + sw), y + h * (b + 0.32));
        let fl = y + h * 0.895;
        c.poly(&[(wx0, wy), (wx1, wy), (wx1 + w * 0.10, fl), (wx0 + w * 0.10, fl)], hx(0xfff6d8));
        c.set_alpha(a0);
    }
    // the finished jobs it has done, on a shelf on the wall: real counts only
    shelf_of_jobs(c, r.life.shelf, x, y, w, h, nq);
    let sp = spots(r, w, h);
    if let Some(t2) = sp.tray {
        results_tray(c, t2.translate(egui::vec2(x, y)), nq);
    }
    if let (Some(wr), None) = (sp.window, window_of(place)) {
        porthole(c, wr.translate(egui::vec2(x, y)), nq);
    }
    let s = h * scale * if r.kind == Kind::Heron { 0.86 } else { 1.0 };
    // what the engine says it is doing: the pose, and a prop any room can hold
    let doing = if act == Act::Ask { None } else { r.life.doing };
    let act = match doing {
        Some(Doing::Speak) => Act::Talk,
        Some(Doing::Think | Doing::Wait) => Act::Think,
        Some(_) => Act::Work,
        None => act,
    };
    let wk = if act == Act::Work && doing.is_none() { (t * 0.35 + r.id * 2.0).sin() } else { 0.0 };
    // thinking: a few slow steps back and forth
    let pace = if doing == Some(Doing::Think) { (t * 0.4 + r.id).sin() * w * 0.05 } else { 0.0 };
    let bx = x + w * at + pace + if wk > 0.75 { (wk - 0.75) * w * 0.2 } else { 0.0 };
    let pastime = idle_pastime(r.id, t);
    // looking around: it turns now and then; waiting: it watches the door
    let dir = if doing == Some(Doing::Wait) {
        -1.0
    } else if doing == Some(Doing::Think) {
        if (t * 0.4 + r.id).cos() < 0.0 { -1.0 } else { 1.0 }
    } else if act == Act::Idle && pastime == Pastime::LookAround && (t / 7.0 + r.id).floor() as i32 % 2 == 1 {
        -1.0
    } else {
        1.0
    };
    // the short moment after a job: fluffed up, or a quiet slump
    let (fluff, slump) = match r.life.moment {
        Some((Moment::Done, p)) => (1.0 + 0.07 * (p * std::f32::consts::PI).sin(), 0.0),
        Some((Moment::Failed, p)) => (1.0, (p * std::f32::consts::PI).sin().max(0.0).min(0.6) * s * 6.0 + if p > 0.5 { s * 3.0 } else { 0.0 }),
        None => (1.0, 0.0),
    };
    let feet = if act == Act::Rest { f - h * 0.02 } else { f };
    if act != Act::Rest {
        contact_shadow(c, bx, feet, s);
    }
    if doing == Some(Doing::Wait) {
        door(c, x, y, w, h, f, s);
    }
    birds::bird(c, bx, feet + slump, s * fluff, r.kind, r.plum, Opts { t, id: r.id, act, dir, letter, ..Default::default() });
    if act == Act::Idle {
        draw_pastime(c, pastime, bx, f, s, t, r);
    }
    // props a little larger than the bird's own scale, so they read
    if let Some(d) = doing {
        draw_doing(c, d, bx, f, s * 1.3, t, r);
    }
    if let Some((m, p)) = r.life.moment {
        draw_moment(c, m, p, bx, f, s * 1.3, x + w * 0.86);
    }
    if act == Act::Rest {
        let bw = (w * 0.46).min(h * 0.72);
        c.bx(bx - bw / 2.0, f - h * 0.21, bw, h * 0.2, h * 0.08, m(0xc98d58, 0x7d4a3f, nq));
        c.bx(bx - bw / 2.0 - 3.0, f - h * 0.23, bw + 6.0, h * 0.07, h * 0.035, m(0xfff3da, 0xd9b99a, nq));
        birds::zzz(c, bx + h * 0.22, y + h * 0.36, t, Color32::WHITE);
    }
    c.restore();
    if act == Act::Ask {
        birds::call_for(c, bx + s * 10.0, f - s * 108.0, t, r.life.stuck);
    }
    bx
}

/// A low tray on the floor with the latest results in it.
fn results_tray(c: &mut Canvas, r: Rect, nq: f32) {
    let (x, y, w, h) = (r.min.x, r.min.y, r.width(), r.height());
    let a0 = c.alpha();
    c.set_alpha(a0 * 0.16);
    c.ell(x + w * 0.55, y + h * 0.98, w * 0.6, h * 0.12, hx(0x2a1606));
    c.set_alpha(a0);
    for k in 0..3 {
        let kf = k as f32;
        c.save();
        c.translate(x + w * 0.5, y + h * (0.42 - kf * 0.1));
        c.rotate(-0.06 + kf * 0.05);
        c.bx(-w * 0.42, -h * 0.12, w * 0.84, h * 0.3, 1.5, if k == 2 { Color32::WHITE } else { hx(0xf4efe2) });
        c.restore();
    }
    c.rect(x + w * 0.24, y + h * 0.2, w * 0.4, 1.5, hx(0xb9b2a2));
    c.bx(x, y + h * 0.45, w, h * 0.5, 3.0, m(0x8f5a35, 0x5d3832, nq));
    c.bx(x, y + h * 0.45, w, h * 0.1, 2.0, m(0xb57546, 0x7d4a3f, nq));
}

/// A round window, for rooms built without one, onto the agent's browser.
fn porthole(c: &mut Canvas, r: Rect, nq: f32) {
    let (cx, cy, rr) = (r.center().x, r.center().y, r.width() * 0.5);
    c.ell(cx, cy, rr, rr, Color32::WHITE);
    c.ell(cx, cy, rr * 0.82, rr * 0.82, m(0xa9e2ee, 0x173f48, nq));
    c.rect(cx - 1.5, cy - rr * 0.82, 3.0, rr * 1.64, Color32::WHITE);
    c.rect(cx - rr * 0.82, cy - 1.5, rr * 1.64, 3.0, Color32::WHITE);
}

/// A soft shadow where the bird stands, under one light from the upper left.
pub fn contact_shadow(c: &mut Canvas, bx: f32, f: f32, s: f32) {
    let a0 = c.alpha();
    c.set_alpha(a0 * 0.18);
    c.ell(bx + s * 6.0, f + s * 1.5, s * 30.0, s * 4.5, hx(0x2a1606));
    c.set_alpha(a0 * 0.12);
    c.ell(bx + s * 6.0, f + s * 1.5, s * 40.0, s * 6.5, hx(0x2a1606));
    c.set_alpha(a0);
}

/// A door ajar at the left wall, the one a waiting agent watches.
fn door(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, f: f32, s: f32) {
    let dw = (w * 0.11).max(s * 26.0);
    let dh = (h * 0.5).max(s * 70.0).min(f - y - 4.0);
    let dx = x + w * 0.04;
    c.bx(dx - 3.0, f - dh - 3.0, dw + 6.0, dh + 3.0, 2.0, hx(0x6b4226));
    c.rect(dx, f - dh, dw, dh, hx(0x2c1c14));
    // the door itself, swung a little open
    c.poly(&[(dx, f - dh), (dx + dw * 0.72, f - dh + dh * 0.04), (dx + dw * 0.72, f - dh * 0.04), (dx, f)], hx(0xa8643a));
    c.ell(dx + dw * 0.62, f - dh * 0.48, s * 2.2, s * 2.2, hx(0xf5c344));
    // light from the hall
    let a0 = c.alpha();
    c.set_alpha(a0 * 0.35);
    c.poly(&[(dx + dw * 0.72, f - dh * 0.96), (dx + dw, f - dh), (dx + dw * 1.9, f + 1.0), (dx + dw * 0.72, f)], hx(0xffe9a8));
    c.set_alpha(a0);
}

/// Finished jobs as spines on a shelf: one for each, two rows, the oldest
/// left. Past what fits, the shelves stay full (the count is in the words).
fn shelf_of_jobs(c: &mut Canvas, n: u32, x: f32, y: f32, w: f32, h: f32, nq: f32) {
    if n == 0 {
        return;
    }
    let u = (h / 190.0).max(0.6);
    let sw = (w * 0.30).min(h * 0.55);
    let (sx, sy) = (x + w * 0.05, y + h * 0.20);
    let per = ((sw - 4.0 * u) / (5.0 * u)).floor().max(1.0) as u32;
    let shown = n.min(per * 2);
    let wood = m(0x8f5a35, 0x5d3832, nq);
    const SPINES: [u32; 7] = [0xd9483b, 0x2f8a86, 0xf5c344, 0x4f6fb0, 0x8fbf5a, 0xe8a0b4, 0xfff3da];
    for row in 0..2u32 {
        let in_row = shown.saturating_sub(row * per).min(per);
        if in_row == 0 && row > 0 {
            break;
        }
        let py = sy + row as f32 * 22.0 * u;
        for k in 0..in_row {
            let j = row * per + k;
            let tall = [15.0, 13.0, 16.0, 12.0, 14.0][(j % 5) as usize] * u;
            c.rect(sx + 2.0 * u + k as f32 * 5.0 * u, py - tall, 4.0 * u, tall, hx(SPINES[(j * 3 % 7) as usize]));
        }
        c.bx(sx, py, sw, 3.0 * u, 1.0, wood);
        let a0 = c.alpha();
        c.set_alpha(a0 * 0.15);
        c.rect(sx, py + 3.0 * u, sw, 3.0 * u, hx(0x2a1606));
        c.set_alpha(a0);
    }
}

/// The prop for what the engine says the agent is doing. Drawn by the bird,
/// so every room can show every activity whatever its furniture.
fn draw_doing(c: &mut Canvas, d: Doing, bx: f32, f: f32, s: f32, t: f32, r: &Resident) {
    match d {
        Doing::Read => {
            // an open book held up, a page turning every few seconds
            let (cx, cy) = (bx + s * 36.0, f - s * 50.0);
            let turn = (t / 4.0 + r.id).fract();
            c.save();
            c.translate(cx, cy);
            c.rotate(-0.2);
            c.bx(-s * 14.0, -s * 10.0, s * 14.0, s * 19.0, s * 1.5, Color32::WHITE);
            c.bx(s * 0.5, -s * 10.0, s * 14.0, s * 19.0, s * 1.5, hx(0xf4efe2));
            for k in 0..4 {
                c.rect(-s * 11.0, -s * 6.0 + k as f32 * s * 3.6, s * 9.0, s * 1.2, hx(0xb9b2a2));
                c.rect(s * 3.0, -s * 6.0 + k as f32 * s * 3.6, s * 9.0, s * 1.2, hx(0xb9b2a2));
            }
            if turn < 0.12 {
                let k = 1.0 - turn / 0.12;
                c.poly(&[(0.0, -s * 10.0), (s * 13.0 * k, -s * 13.0), (s * 13.0 * k, s * 6.0), (0.0, s * 9.0)], Color32::WHITE);
            }
            c.rect(-s * 1.0, -s * 10.0, s * 2.0, s * 19.0, r.plum.d);
            c.restore();
        }
        Doing::Write => {
            // a writing slope in front, the page filling line by line
            let (px, py) = (bx + s * 30.0, f - s * 44.0);
            c.poly(&[(px - s * 4.0, f), (px + s * 4.0, py + s * 22.0), (px + s * 30.0, py + s * 22.0), (px + s * 36.0, f)], hx(0x8f5a35));
            c.save();
            c.translate(px, py);
            c.rotate(-0.12);
            c.bx(0.0, 0.0, s * 30.0, s * 24.0, s * 1.5, Color32::WHITE);
            let lines = 6;
            let done = (t * 0.5 + r.id).rem_euclid(lines as f32 + 1.0);
            for k in 0..lines {
                let fill = (done - k as f32).clamp(0.0, 1.0);
                if fill > 0.0 {
                    c.rect(s * 4.0, s * 4.0 + k as f32 * s * 3.2, s * 22.0 * fill, s * 1.3, hx(0x3c4a66));
                }
            }
            // the pen at the end of the line being written
            let k = (done.floor() as i32).clamp(0, lines - 1) as f32;
            let pxn = s * 4.0 + s * 22.0 * (done - k).clamp(0.0, 1.0);
            c.begin();
            c.move_to(pxn, s * 4.0 + k * s * 3.2);
            c.line_to(pxn + s * 7.0, s * 4.0 + k * s * 3.2 - s * 9.0);
            c.stroke(s * 1.8, hx(0x2a1606), true);
            c.restore();
        }
        Doing::Run => {
            // a small machine by its feet that hums, with sparks off the tool
            let (mx, my) = (bx + s * 44.0, f);
            let hum = (t * 14.0).sin() * s * 0.6;
            c.bx(mx - s * 14.0 + hum, my - s * 24.0, s * 28.0, s * 24.0, s * 3.0, hx(0x4f6fb0));
            c.bx(mx - s * 10.0 + hum, my - s * 20.0, s * 20.0, s * 9.0, s * 1.5, hx(0x1f2a44));
            let blink = (t * 2.0).fract() < 0.5;
            c.ell(mx - s * 6.0 + hum, my - s * 15.5, s * 1.6, s * 1.6, if blink { hx(0x8fe39a) } else { hx(0x2f6b3a) });
            c.rect(mx - s * 3.0 + hum, my - s * 16.5, s * 9.0, s * 1.4, hx(0x8fe39a));
            for q in 0..5 {
                let qf = q as f32;
                let p = (t * 1.6 + qf / 5.0 + r.id).rem_euclid(1.0);
                let a0 = c.alpha();
                c.set_alpha(a0 * (1.0 - p));
                c.ell(mx + (qf * 1.7).cos() * p * s * 18.0, my - s * 26.0 - (qf * 0.9 + 0.5).sin().abs() * p * s * 16.0, s * 1.4, s * 1.4, hx(0xffd36b));
                c.set_alpha(a0);
            }
        }
        Doing::Web => {
            // a globe on a stand, turning slowly
            let (gx, gy, gr) = (bx + s * 46.0, f - s * 40.0, s * 13.0);
            c.rect(gx - s * 1.2, gy + gr, s * 2.4, f - gy - gr - s * 3.0, hx(0x6b4226));
            c.bx(gx - s * 9.0, f - s * 4.0, s * 18.0, s * 4.0, s * 1.5, hx(0x6b4226));
            c.ell(gx, gy, gr, gr, hx(0x5fb0d9));
            c.save();
            c.begin();
            c.arc(gx, gy, gr, 0.0, std::f32::consts::TAU);
            c.clip();
            let spin = (t * 0.25 + r.id).rem_euclid(1.0);
            for k in 0..3 {
                let lx = gx - gr * 1.6 + ((spin + k as f32 / 3.0).rem_euclid(1.0)) * gr * 3.2;
                c.ell(lx, gy - gr * 0.25, gr * 0.42, gr * 0.3, hx(0x8fbf5a));
                c.ell(lx + gr * 0.25, gy + gr * 0.4, gr * 0.28, gr * 0.22, hx(0x8fbf5a));
            }
            c.restore();
            c.begin();
            c.arc(gx, gy, gr + s * 2.2, -2.2, 0.9);
            c.stroke(s * 1.6, hx(0xc98d58), false);
        }
        Doing::Think => {
            // three slow dots rising over its head
            for k in 0..3 {
                let p = (t * 0.35 + k as f32 / 3.0).rem_euclid(1.0);
                let a0 = c.alpha();
                c.set_alpha(a0 * (1.0 - p) * 0.7);
                c.ell(bx + s * (8.0 + k as f32 * 7.0), f - s * (112.0 + p * 18.0), s * (2.0 + k as f32 * 0.8), s * (2.0 + k as f32 * 0.8), hx(0x3c4a66));
                c.set_alpha(a0);
            }
        }
        Doing::Speak => {
            // a small speech balloon that breathes with its words
            let k = 1.0 + (t * 4.0).sin() * 0.05;
            let (sx, sy) = (bx + s * 22.0, f - s * 118.0);
            c.bx(sx, sy, s * 30.0 * k, s * 16.0 * k, s * 7.0, Color32::WHITE);
            c.poly(&[(sx + s * 4.0, sy + s * 14.0 * k), (sx + s * 2.0, sy + s * 22.0), (sx + s * 12.0, sy + s * 14.0 * k)], Color32::WHITE);
            for q in 0..3 {
                let on = ((t * 3.0).floor() as i32).rem_euclid(4) > q;
                c.ell(sx + s * (8.0 + q as f32 * 7.0) * k, sy + s * 8.0 * k, s * 1.8, s * 1.8, if on { hx(0x3c4a66) } else { hx(0xc9cfd9) });
            }
        }
        Doing::Wait | Doing::Work => {}
    }
}

/// A job just ended. Done: the page goes into a tray. Failed: a crumpled
/// page at its feet. Never a joke.
fn draw_moment(c: &mut Canvas, m: Moment, p: f32, bx: f32, f: f32, s: f32, tray_x: f32) {
    let (tx, ty) = (tray_x, f);
    match m {
        Moment::Done => {
            // the tray on the floor, and the page arcing into it
            c.bx(tx - s * 16.0, ty - s * 8.0, s * 32.0, s * 8.0, s * 2.0, hx(0x8f5a35));
            c.rect(tx - s * 13.0, ty - s * 10.0, s * 26.0, s * 2.5, hx(0xfff8ea));
            let q = (p / 0.7).min(1.0);
            let (px, py) = (bx + (tx - bx) * q, f - s * 60.0 + (s * 60.0 - s * 12.0) * q - (q * std::f32::consts::PI).sin() * s * 26.0);
            c.save();
            c.translate(px, py);
            c.rotate((1.0 - q) * 0.6);
            c.bx(-s * 10.0, -s * 7.0, s * 20.0, s * 14.0, s * 1.2, Color32::WHITE);
            c.rect(-s * 7.0, -s * 3.0, s * 14.0, s * 1.2, hx(0xb9b2a2));
            c.rect(-s * 7.0, s * 1.0, s * 10.0, s * 1.2, hx(0xb9b2a2));
            c.restore();
        }
        Moment::Failed => {
            // a crumpled page rolls to a stop
            let q = p.min(0.6) / 0.6;
            let cx = bx + s * 28.0 + q * s * 14.0;
            c.save();
            c.translate(cx, f - s * 6.0);
            c.rotate(q * 3.0);
            c.poly(&[(-s * 6.0, -s * 4.0), (-s * 1.0, -s * 6.5), (s * 5.5, -s * 3.0), (s * 6.0, s * 3.0), (s * 1.0, s * 6.0), (-s * 5.0, s * 4.0)], hx(0xe9e2d2));
            c.begin();
            c.move_to(-s * 3.0, -s * 2.0);
            c.line_to(s * 2.0, s * 1.0);
            c.line_to(-s * 1.0, s * 3.0);
            c.stroke(s * 0.9, hx(0xa59a86), false);
            c.restore();
        }
    }
}

/// What an agent does with itself while it's off duty by day.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pastime {
    Tea,
    LookAround,
    Plant,
    Book,
}

/// Chosen per agent, and changed every few minutes.
pub fn idle_pastime(id: f32, t: f32) -> Pastime {
    let k = ((id * 7.3).floor() as i64 + (t / 150.0).floor() as i64).rem_euclid(4);
    [Pastime::Tea, Pastime::LookAround, Pastime::Plant, Pastime::Book][k as usize]
}

fn draw_pastime(c: &mut Canvas, p: Pastime, bx: f32, f: f32, s: f32, t: f32, r: &Resident) {
    let phase = (t / 6.0 + r.id).fract();
    match p {
        Pastime::Tea => {
            // a cup, raised to the beak for a sip every few seconds
            let (cx, cy) = if phase < 0.25 { (bx + s * 42.0, f - s * 70.0) } else { (bx + s * 40.0, f - s * 44.0) };
            c.bx(cx - s * 7.0, cy - s * 8.0, s * 14.0, s * 12.0, s * 2.5, Color32::WHITE);
            c.begin();
            c.arc(cx + s * 8.0, cy - s * 2.0, s * 4.0, -1.4, 1.4);
            c.stroke(s * 2.2, Color32::WHITE, false);
            c.rect(cx - s * 5.0, cy - s * 6.5, s * 10.0, s * 2.0, hx(0xb8794a));
        }
        Pastime::Plant => {
            // a pot by its feet, and a small can tipped over it now and then
            let px = bx + s * 60.0;
            c.bx(px - s * 9.0, f - s * 16.0, s * 18.0, s * 16.0, s * 3.0, hx(0xc4683f));
            c.ell_r(px - s * 5.0, f - s * 26.0, s * 6.0, s * 11.0, hx(0x2f8a53), -0.4);
            c.ell_r(px + s * 5.0, f - s * 28.0, s * 6.0, s * 12.0, hx(0x57b157), 0.4);
            if phase < 0.35 {
                c.save();
                c.translate(bx + s * 40.0, f - s * 46.0);
                c.rotate(0.5);
                c.bx(-s * 8.0, -s * 6.0, s * 16.0, s * 12.0, s * 3.0, hx(0x6fa8dc));
                c.rect(s * 7.0, -s * 3.0, s * 10.0, s * 2.5, hx(0x6fa8dc));
                c.restore();
                for k in 0..3 {
                    c.ell(px - s * 4.0 + k as f32 * s * 4.0, f - s * 36.0 + k as f32 * s * 3.0, s * 1.4, s * 2.0, hx(0xa9e2ee));
                }
            }
        }
        Pastime::Book => {
            // an open book; a page turns every few seconds
            let (cx, cy) = (bx + s * 34.0, f - s * 46.0);
            c.save();
            c.translate(cx, cy);
            c.rotate(-0.25);
            c.bx(-s * 13.0, -s * 9.0, s * 13.0, s * 17.0, s * 1.5, Color32::WHITE);
            c.bx(s * 0.5, -s * 9.0, s * 13.0, s * 17.0, s * 1.5, hx(0xf4efe2));
            if phase < 0.15 {
                c.poly(&[(0.0, -s * 9.0), (s * 9.0, -s * 13.0), (s * 9.0, s * 4.0), (0.0, s * 8.0)], Color32::WHITE);
            }
            c.rect(-s * 1.0, -s * 9.0, s * 2.0, s * 17.0, r.plum.d);
            c.restore();
        }
        Pastime::LookAround => {}
    }
}

// ------------------------------------------------------------ the town behind

pub fn sky_town(k: &mut Canvas, w: f32, h: f32, nq: f32) {
    let g = k.vgrad(0.0, h, &[m(0x79cfd0, 0x0d3436, nq), m(0xc9ecd9, 0x1d5a55, nq), m(0xffe7c2, 0x3f8274, nq)]);
    k.rect(0.0, 0.0, w, h, g);
    let row = |k: &mut Canvas, base: f32, fc: Color32, win: Color32, sd: f32, hh: f32| {
        let (mut x, mut i) = (-30.0_f32, 0.0_f32);
        while x < w {
            let bw = 60.0 + rnd(i + sd) * 60.0;
            let bh = hh * (0.6 + rnd(i * 3.0 + sd) * 0.6);
            k.rect(x, base - bh, bw, h, fc);
            k.poly(&[(x - 3.0, base - bh + 1.0), (x + bw / 2.0, base - bh - 24.0 - rnd(i) * 20.0), (x + bw + 3.0, base - bh + 1.0)], fc);
            for a in 0..3 {
                for b in 0..4 {
                    if rnd(i * 20.0 + a as f32 * 4.0 + b as f32 + sd) > 0.5 {
                        k.bx(x + 11.0 + a as f32 * (bw - 26.0) / 2.4, base - bh + 16.0 + b as f32 * 30.0, 9.0, 13.0, 1.0, win);
                    }
                }
            }
            x += bw + 4.0;
            i += 1.0;
        }
    };
    row(k, h * 0.93, m(0xa5d9c9, 0x184a48, nq), m(0xd8f2e4, 0x4d8a6d, nq), 3.0, h * 0.36);
    row(k, h * 0.95, m(0x6dbba9, 0x113b3b, nq), m(0xa7ddc9, 0xd9b65c, nq), 40.0, h * 0.22);
    k.rect(0.0, h * 0.925, w, h, m(0x4f8f5b, 0x0d2c2b, nq));
    k.rect(0.0, h * 0.955, w, h, m(0xe9d3a7, 0x2b4a45, nq));
}

/// Trees along the town's edge, dressed for the season: blossom in
/// spring, deep green in summer, turned in autumn, bare and snowy in winter.
pub fn season_trees(k: &mut Canvas, w: f32, h: f32, nq: f32, s: crate::daylight::Season) {
    if !(s.snow || s.blossom || s.summer || s.autumn) {
        return;
    }
    let base = h * 0.86;
    let trunk = m(0x7a4f32, 0x2e2420, nq);
    let crowns: [u32; 3] = if s.blossom {
        [0xffb7d0, 0xffe3ee, 0xf48fb5]
    } else if s.summer {
        [0x2f8f3a, 0x3fa34a, 0x23743a]
    } else if s.autumn {
        [0xe8742a, 0xc9452a, 0xf0b43a]
    } else {
        [0xf6f9ff, 0xe6eef8, 0xffffff]
    };
    let mut x = 18.0;
    let mut i = 0usize;
    while x < w {
        let r = h * (0.045 + 0.014 * ((i * 7) % 3) as f32);
        let th = r * 1.5;
        k.rect(x - r * 0.12, base - th, r * 0.24, th, trunk);
        let dim = |c: u32| mix(hx(c), m(0x0d3436, 0x0d3436, 1.0), 0.75 * nq);
        if s.snow {
            // bare branches with snow on top
            k.line(&[(x, base - th), (x - r * 0.7, base - th - r * 1.0)], r * 0.12, trunk, true);
            k.line(&[(x, base - th), (x + r * 0.6, base - th - r * 1.2)], r * 0.12, trunk, true);
            k.line(&[(x, base - th * 0.8), (x, base - th - r * 1.4)], r * 0.14, trunk, true);
            k.ell(x, base - th - r * 1.35, r * 0.3, r * 0.12, dim(crowns[0]));
            k.ell(x - r * 0.65, base - th - r * 0.95, r * 0.25, r * 0.1, dim(crowns[1]));
        } else {
            k.ell(x, base - th - r * 0.7, r, r * 0.95, dim(crowns[i % 3]));
            k.ell(x - r * 0.45, base - th - r * 0.35, r * 0.7, r * 0.6, dim(crowns[(i + 1) % 3]));
            k.ell(x + r * 0.5, base - th - r * 0.4, r * 0.65, r * 0.55, dim(crowns[(i + 2) % 3]));
        }
        if s.autumn {
            // a few fallen leaves at its foot
            for q in 0..3 {
                k.ell(x - r * 0.6 + q as f32 * r * 0.6, base + 2.0, r * 0.18, r * 0.06, dim(crowns[q % 3]));
            }
        }
        x += 46.0 + ((i * 37) % 40) as f32;
        i += 1;
    }
}

// ------------------------------------------------------------ Home: the house

/// How the house is laid out for a view `w` x `h` (the visible part) and
/// `n` residents: three to a floor, at least one floor; past three floors
/// the scene grows taller than the view and scrolls.
#[derive(Clone, Copy, Debug)]
pub struct HouseLayout {
    pub x0: f32,
    pub w: f32,
    pub top: f32,
    pub ry: f32,
    pub bot: f32,
    pub rh: f32,
    pub cw: f32,
    pub floors: usize,
    /// The whole scene's height (more than the view past three floors).
    pub height: f32,
}

pub fn house_layout(vw: f32, vh: f32, n: usize, night: bool) -> HouseLayout {
    let floors = n.div_ceil(3).max(1);
    let w = (vw * 0.84).min(vh * if night { 1.0 } else { 1.18 });
    let x0 = (vw - w) / 2.0;
    let top3 = vh * if night { 0.31 } else { 0.185 };
    let bot3 = vh * 0.93;
    let rh = (bot3 - top3) / 3.0;
    let extra = floors.saturating_sub(3) as f32 * rh;
    let height = vh + extra;
    let bot = height - vh * 0.07;
    let top = bot - floors as f32 * rh;
    HouseLayout { x0, w, top, ry: top - vh * 0.14, bot, rh, cw: w / 3.0, floors, height }
}

/// The room rect for resident `i`, relative to the scene's top-left.
pub fn room_rect(l: &HouseLayout, i: usize) -> Rect {
    let x = l.x0 + (i % 3) as f32 * l.cw + 4.0;
    let y = l.top + (i / 3) as f32 * l.rh + 4.0;
    Rect::from_min_size(egui::pos2(x, y), egui::vec2(l.cw - 8.0, l.rh - 10.0))
}

/// What Home's scene needs to know.
pub struct HomeScene<'a> {
    pub residents: &'a [Resident],
    /// At least this many rooms, lit or not (the welcome's empty house).
    pub min_rooms: usize,
    pub t: f32,
    pub nq: f32,
    pub sel: Option<usize>,
    pub letter: Option<Letter>,
    /// The night shift's progress (0 to 1) when one is running: the moon
    /// is drawn on its arc there.
    pub shift: Option<f32>,
    /// The part of the scene on screen: birds outside it aren't drawn.
    pub visible: Rect,
    pub weather: Weather,
}

/// The light and the season over the house.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Weather {
    pub season: crate::daylight::Season,
    /// The golden hour's warmth, 0 to 1 ("By the clock" only).
    pub warm: f32,
    /// Where the sun (or by night the moon) is on its arc, 0 to 1, when the
    /// house follows the clock.
    pub sun: Option<f32>,
}

/// The words on the group room's table and the wood under them. Only the
/// two tested palettes: the wood snaps at the middle of the evening, so the
/// names never sit on a half-way colour.
pub fn seat_ink(nq: f32) -> (Color32, Color32) {
    if nq < 0.5 { (hx(0x2a1606), hx(0xc98d58)) } else { (hx(0xfdf3dc), hx(0x8a5748)) }
}

/// Paint Home's scene into `rect` (the whole scene, maybe taller than the
/// view). `vh` is the visible height. Returns the rooms, for clicks.
pub fn home(c: &mut Canvas, rect: Rect, vh: f32, s: &HomeScene) -> Vec<Hit> {
    let (sw, t, nq) = (rect.width(), s.t, s.nq);
    let night = s.shift.is_some();
    let l = house_layout(sw, vh, s.residents.len().max(s.min_rooms), night);
    let h = l.height;
    let o = rect.min;
    let qn = (nq * 14.0).round() / 14.0;
    let sky = layer("house-sky", format!("{sw}x{h}:{qn}"), Rect::from_min_size(o, egui::vec2(sw, h)), |k| sky_town(k, sw, h, qn));
    c.shapes.extend(sky.iter().cloned());
    c.save();
    c.translate(o.x, o.y);
    // the sun by day, or the moon on its arc through the night shift
    let wx = s.weather;
    let mp = s.shift.or(wx.sun).unwrap_or(0.93);
    let mx = lerp(sw * 0.05, sw * 0.95, mp);
    let arc_y = |p: f32| l.top - vh * 0.31 + vh * (0.24 - 0.17 * (p * PI).sin());
    let my = if night || wx.sun.is_some() { arc_y(mp).max(vh * 0.07) } else { l.top - vh * 0.185 + vh * 0.09 };
    if wx.warm > 0.01 {
        // the golden hour: warm light low in the sky
        let a0 = c.alpha();
        c.set_alpha(a0 * wx.warm * (1.0 - nq * 0.6));
        let g = c.vgrad(0.0, h, &[crate::theme::rgba(255, 196, 120, 0), crate::theme::rgba(255, 170, 96, 120), crate::theme::rgba(255, 150, 90, 150)]);
        c.rect(0.0, 0.0, sw, h, g);
        c.set_alpha(a0);
    }
    if night {
        for i in 0..=40 {
            let p = i as f32 / 40.0;
            c.ell(lerp(sw * 0.05, sw * 0.95, p), arc_y(p), 1.4, 1.4, crate::theme::rgba(244, 236, 200, 90));
        }
    }
    let sun = m(0xfff1a8, 0xf4ecc8, nq);
    let sun = if wx.warm > 0.01 && nq < 0.5 { mix(sun, hx(0xffc27a), wx.warm) } else { sun };
    c.ell(mx, my, vh * 0.045, vh * 0.045, sun);
    if wx.season.snow {
        // slow flakes falling over the whole scene
        let a0 = c.alpha();
        c.set_alpha(a0 * 0.85);
        let flakes = ((sw * h) / 9000.0).min(140.0) as i32;
        for i in 0..flakes {
            let fi = i as f32;
            let sp = 7.0 + rnd(fi * 3.1) * 7.0;
            let y = (rnd(fi * 7.3) * h + t * sp).rem_euclid(h);
            let x = rnd(fi * 1.7) * sw + (t * 0.3 + fi).sin() * 9.0;
            let r = 1.3 + rnd(fi * 5.9) * 1.6;
            if s.visible.contains(o + egui::vec2(x, y)) {
                c.ell(x, y, r, r, hx(0xffffff));
            }
        }
        c.set_alpha(a0);
    }
    c.restore();
    // the house itself: cached, it only changes with size, evening and rooms
    let places: String = s.residents.iter().map(|r| (b'a' + r.place as u8) as char).collect();
    let snow = wx.season.snow;
    let lights = wx.season.lights;
    let still = layer("house-home", format!("{sw}x{h}:{vh}:{qn}:{places}:{night}:{}:{snow}:{lights}", s.min_rooms),  Rect::from_min_size(o, egui::vec2(sw, h)), |k| {
        let fc = m(0xf4efe2, 0xc9b79c, qn);
        let (x0, w, top, ry, bot) = (l.x0, l.w, l.top, l.ry, l.bot);
        let e = 40.0_f32.min(x0 * 0.6);
        let roof = [(x0 - e, top + 1.0), (x0 + w * 0.13, ry), (x0 + w * 0.87, ry), (x0 + w + e, top + 1.0)];
        k.poly(&roof, m(0xd9483b, 0x8d2f3c, qn));
        k.save();
        k.begin();
        for (i, (x, y)) in roof.iter().enumerate() {
            if i == 0 { k.move_to(*x, *y) } else { k.line_to(*x, *y) }
        }
        k.clip();
        let tile = m(0xb8362c, 0x702534, qn);
        let (mut y, mut r) = (ry, 0);
        while y < top {
            let mut x = x0 - 60.0 + (r % 2) as f32 * 11.0;
            while x < x0 + w + 60.0 {
                k.begin();
                k.arc(x, y, 11.0, 0.0, PI);
                k.stroke(2.0, tile, false);
                x += 22.0;
            }
            y += 15.0;
            r += 1;
        }
        k.restore();
        if snow {
            // snow lying along the ridge and down the slopes
            let white = m(0xffffff, 0xdfe8f0, qn);
            k.begin();
            k.move_to(roof[0].0 + 6.0, roof[0].1 - 4.0);
            k.line_to(roof[1].0, roof[1].1 + 2.0);
            k.line_to(roof[2].0, roof[2].1 + 2.0);
            k.line_to(roof[3].0 - 6.0, roof[3].1 - 4.0);
            k.stroke(9.0, white, true);
            let mut x = roof[1].0 + 18.0;
            while x < roof[2].0 - 10.0 {
                k.ell(x, ry + 6.0, 9.0 + rnd(x) * 7.0, 5.0 + rnd(x * 1.3) * 3.0, white);
                x += 24.0 + rnd(x * 0.7) * 16.0;
            }
        }
        k.bx(x0 + w * 0.72, ry - vh * 0.037, 32.0, vh * 0.075, 2.0, m(0xb8623f, 0x6d3a38, qn));
        if snow {
            k.bx(x0 + w * 0.72 - 7.0, ry - vh * 0.042 - 6.0, 46.0, 9.0, 4.0, m(0xffffff, 0xdfe8f0, qn));
        }
        k.bx(x0 + w * 0.72 - 5.0, ry - vh * 0.042, 42.0, 8.0, 2.0, m(0x8f4527, 0x4f2a30, qn));
        for uu in [0.32, 0.5] {
            let (x, y) = (x0 + w * uu, ry + vh * 0.07);
            k.ell(x, y, 24.0, 24.0, fc);
            k.ell(x, y, 18.0, 18.0, m(0x8cc8dd, 0xffd98a, qn));
            k.rect(x - 1.5, y - 18.0, 3.0, 36.0, fc);
            k.rect(x - 18.0, y - 1.5, 36.0, 3.0, fc);
        }
        k.bx(x0 - 12.0, top - 6.0, w + 24.0, bot - top + 10.0, 3.0, fc);
        let rooms = l.floors * 3;
        // the rooms nobody lives in yet, in the house's own order
        let mut free = (0..PLACES.len()).filter(|p| !s.residents.iter().any(|r| r.place % PLACES.len() == *p));
        for i in 0..rooms {
            let rr = room_rect(&l, i);
            match s.residents.get(i) {
                Some(res) => room_paint(k, res.place, rr.min.x, rr.min.y, rr.width(), rr.height(), qn),
                // a room nobody lives in yet: furnished, with the light off
                None => {
                    room_paint(k, free.next().unwrap_or(i % PLACES.len()), rr.min.x, rr.min.y, rr.width(), rr.height(), qn);
                    // a room waiting for someone: the light off, but not dead
                    k.rect(rr.min.x, rr.min.y, rr.width(), rr.height(), crate::theme::rgba(24, 30, 44, 84));
                    let a0 = k.alpha();
                    k.set_alpha(a0 * 0.16);
                    let (rx, ry2, rw, rh2) = (rr.min.x, rr.min.y, rr.width(), rr.height());
                    k.poly(&[(rx + rw * 0.30, ry2), (rx + rw * 0.56, ry2), (rx + rw * 0.74, ry2 + rh2 * 0.9), (rx + rw * 0.36, ry2 + rh2 * 0.9)], m(0xfff3c4, 0xbcd4ff, qn));
                    k.set_alpha(a0);
                }
            }
        }
        for i in 0..9 {
            let fi = i as f32;
            let x = if i < 4 { x0 - 26.0 - fi * 26.0 } else { x0 + w + 26.0 + (fi - 4.0) * 28.0 };
            let (y, bh) = (h - vh * 0.07, 16.0 + rnd(fi) * 22.0);
            k.ell(x, y - bh * 0.3, 19.0, bh * 0.8, m(0x3a7a4b, 0x123f39, qn));
            if snow {
                k.ell(x, y - bh * 0.9, 15.0, 6.0, m(0xffffff, 0xdfe8f0, qn));
            } else {
                k.ell(x + 6.0, y - bh * 0.55, 5.0, 5.0, hx([0xff8b6d, 0xffd45c, 0xffffff][i % 3]));
            }
        }
        if snow {
            // the garden under snow
            k.rect(0.0, h * 0.958, sw, h, m(0xf6f9fc, 0xb9c8d6, qn));
            let mut x = -20.0;
            while x < sw + 20.0 {
                k.ell(x, h * 0.958, 30.0 + rnd(x) * 30.0, 6.0 + rnd(x * 2.1) * 5.0, m(0xf6f9fc, 0xb9c8d6, qn));
                x += 50.0 + rnd(x * 0.3) * 30.0;
            }
        }
        if lights {
            // a string of lights along the eaves, glowing more at night
            const BULBS: [u32; 5] = [0xe8574a, 0xf5c344, 0x58b36a, 0x5b8fe0, 0xfff6d8];
            let (ax, bx2, ey) = (x0 - e + 10.0, x0 + w + e - 10.0, top - 2.0);
            let n = ((bx2 - ax) / 30.0).floor().max(2.0) as i32;
            let step = (bx2 - ax) / n as f32;
            k.begin();
            for j in 0..=n * 4 {
                let u = j as f32 / 4.0;
                let sag = (u.fract() * PI).sin() * 7.0;
                if j == 0 { k.move_to(ax, ey) } else { k.line_to(ax + u * step, ey + sag) }
            }
            k.stroke(1.6, m(0x2c3a33, 0x111a18, qn), false);
            for j in 0..n {
                let (bxp, byp) = (ax + (j as f32 + 0.5) * step, ey + 7.0 + 3.0);
                let col = hx(BULBS[j as usize % BULBS.len()]);
                if qn > 0.2 {
                    let a0 = k.alpha();
                    k.set_alpha(a0 * qn * 0.35);
                    k.ell(bxp, byp, 11.0, 11.0, col);
                    k.set_alpha(a0);
                }
                k.ell(bxp, byp, 3.6, 4.8, col);
            }
        }
    });
    c.shapes.extend(still.iter().cloned());
    c.save();
    c.translate(o.x, o.y);
    // chimney smoke: one puff for each agent at work
    let busy = smoke_puffs(s.residents);
    let a0 = c.alpha();
    for i in 0..busy {
        let p = (t * 0.12 + i as f32 / busy as f32).rem_euclid(1.0);
        c.set_alpha(a0 * (1.0 - p) * 0.55);
        c.ell(l.x0 + l.w * 0.72 + 16.0 + (p * 5.0 + i as f32).sin() * 9.0 + p * 70.0, l.ry - vh * 0.035 + 6.0 - p * 30.0, 8.0 + p * 26.0, 7.0 + p * 18.0, m(0xffffff, 0x9dbcb1, nq));
    }
    c.set_alpha(a0);
    let mut hits = Vec::new();
    for (i, r) in s.residents.iter().enumerate() {
        let rr = room_rect(&l, i);
        hits.push((rr.translate(o.to_vec2()), i));
        if !rr.translate(o.to_vec2()).intersects(s.visible) {
            continue;
        }
        let carrying = s.letter.is_some_and(|lt| lt.from == i && lt.p < 0.05);
        occupied(c, r, r.place, rr.min.x, rr.min.y, rr.width(), rr.height(), t, nq, 0.0066, 0.31, carrying);
        if s.sel == Some(i) {
            c.begin();
            c.rect_path(rr.min.x + 1.0, rr.min.y + 1.0, rr.width() - 2.0, rr.height() - 2.0);
            c.stroke_closed(4.0, Color32::WHITE);
        }
        let tag = if r.paused { format!("{} \u{b7} paused", r.name) } else { r.name.clone() };
        c.tag(rr.min.x + 6.0, rr.min.y + 6.0, &tag, 14.0, hx(0x1c2b2a), m(0xffffff, 0xfff3d6, nq));
    }
    if let Some(lt) = s.letter {
        if let (Some(a), Some(b)) = (hits.get(lt.from), hits.get(lt.to)) {
            let (a, b) = (a.0.translate(-o.to_vec2()), b.0.translate(-o.to_vec2()));
            let (ax, ay, bx, by) = (a.min.x + a.width() * 0.45, a.center().y, b.min.x + b.width() * 0.45, b.center().y);
            let u = ease((lt.p / 0.8).min(1.0));
            let (x, y) = (lerp(ax, bx, u), lerp(ay, by, u) - (u * PI).sin() * l.rh * 0.4);
            if lt.p < 0.82 {
                let dx = if (bx - ax).abs() < 0.01 { 1.0 } else { bx - ax };
                crate::birds::plane(c, x, y, (by - ay - (u * PI).cos() * l.rh * 0.8).atan2(dx), 1.3);
            }
        }
    }
    c.restore();
    hits
}

/// How many puffs of smoke: one for each agent awake and at work.
pub fn smoke_puffs(rs: &[Resident]) -> usize {
    rs.iter().filter(|r| matches!(r.act, Act::Work | Act::Think | Act::Talk)).count()
}

// ------------------------------------------------------------ one agent's room

/// The agent's own room, filling `rect`.
pub fn agent_room(c: &mut Canvas, rect: Rect, r: &Resident, t: f32, nq: f32) {
    agent_room_as(c, "house-room", rect, r, t, nq);
}

/// The same room under its own cache key: stepping in and out redraws it at
/// a new size each frame, and the room's settled picture stays cached.
pub fn agent_room_as(c: &mut Canvas, key: &str, rect: Rect, r: &Resident, t: f32, nq: f32) {
    let (w, h) = (rect.width(), rect.height());
    let qn = (nq * 14.0).round() / 14.0;
    let still = layer(key, format!("{w}x{h}:{qn}:{}", r.place), rect, |k| room_paint(k, r.place, 0.0, 0.0, w, h, qn));
    c.shapes.extend(still.iter().cloned());
    c.save();
    c.translate(rect.min.x, rect.min.y);
    // the bird sits in its room with space around it for what it is doing
    let s = 0.0042_f32.min(w * 0.0047 / h);
    occupied(c, r, r.place, 0.0, 0.0, w, h, t, nq, s, 0.36, false);
    c.restore();
}

// ------------------------------------------------------------ a group room

/// One member at the table.
pub struct Seat<'a> {
    pub r: &'a Resident,
    pub speaking: bool,
}

/// The group room: wallpaper, one long table, everyone around it; whoever
/// is answering stands taller with a speech bubble. Two to nine fit; past
/// nine the last seat says how many more.
/// A name short enough for its seat: the first word, cut when the table is
/// crowded (the full name is in the words the scene is described with).
pub fn seat_name(name: &str, seats: usize) -> String {
    let first = name.split_whitespace().next().unwrap_or(name);
    let most = if seats > 6 { 7 } else if seats > 4 { 9 } else { 12 };
    if first.chars().count() > most {
        format!("{}\u{2026}", first.chars().take(most - 1).collect::<String>())
    } else {
        first.to_string()
    }
}

/// Which part of a room to draw: all of it (flat birds), or for live 3D
/// birds the wall behind them, then the table and names in front, at the
/// birds' own places (`xs`, across the room).
#[derive(Clone, Copy, PartialEq)]
pub enum Part<'a> {
    All,
    Wall,
    Front(&'a [f32]),
}

/// Where the 3D birds stand in a room view: above the table, feet at its top.
pub fn group_birds_rect(rect: Rect, n: usize) -> Rect {
    let (w, h) = (rect.width(), rect.height());
    let f = h * 0.80;
    let up = if n > 5 { 0.34 } else { 0.30 };
    Rect::from_min_max(egui::pos2(rect.min.x + w * 0.05, rect.min.y + f - h * up), egui::pos2(rect.max.x - w * 0.05, rect.min.y + f + h * 0.035))
}

pub fn group(c: &mut Canvas, rect: Rect, seats: &[Seat], more: usize, t: f32, nq: f32) -> Vec<Hit> {
    group_part(c, rect, seats, more, t, nq, Part::All)
}

pub fn group_part(c: &mut Canvas, rect: Rect, seats: &[Seat], more: usize, t: f32, nq: f32, part: Part) -> Vec<Hit> {
    let (w, h) = (rect.width(), rect.height());
    let qn = (nq * 14.0).round() / 14.0;
    let f = h * 0.80;
    let still = layer("house-group", format!("{w}x{h}:{qn}"), rect, |k| {
        let wp = m(0xf7b08a, 0x8a4a4c, qn);
        k.rect(0.0, 0.0, w, h, wp);
        let mut q = 0.0;
        while q < w {
            k.rect(q, 0.0, 32.0, h, mix(wp, hx(0x1a1024), 0.07));
            q += 64.0;
        }
        k.rect(0.0, h * 0.86, w, h, m(0xa5673f, 0x5d3832, qn));
        let mut q = 0.0;
        while q < w {
            k.rect(q, h * 0.86, 3.0, h, m(0x8d5432, 0x4c2c2b, qn));
            q += 60.0;
        }
        k.rect(0.0, h * 0.84, w, h * 0.02, mix(wp, Color32::WHITE, 0.5));
        k.ell(w * 0.5, h * 0.965, w * 0.42, h * 0.028, m(0x2f8a86, 0x205f62, qn));
        k.ell(w * 0.5, h * 0.965, w * 0.37, h * 0.021, m(0x48a7a1, 0x2b7476, qn));
        // two tall windows either side of the board, the day (or the night)
        // outside, and their light falling across the floor
        for wx in [w * 0.07, w * 0.77] {
            let (ww, wy, wh) = (w * 0.16, h * 0.10, h * 0.34);
            k.bx(wx - 6.0, wy - 6.0, ww + 12.0, wh + 12.0, 6.0, m(0xfff8ea, 0xd9b99a, qn));
            k.rect(wx, wy, ww, wh, m(0x8cd0ea, 0x2b2f5e, qn));
            k.bx4(wx, wy + wh * 0.8, ww, wh * 0.2, [ww * 0.5, ww * 0.3, 0.0, 0.0], m(0x8fbf5a, 0x223a3a, qn));
            k.rect(wx + ww / 2.0 - 3.0, wy, 6.0, wh, m(0xfff8ea, 0xd9b99a, qn));
            k.rect(wx, wy + wh * 0.45 - 3.0, ww, 6.0, m(0xfff8ea, 0xd9b99a, qn));
            k.bx(wx - 10.0, wy + wh + 4.0, ww + 20.0, 8.0, 3.0, m(0xe9d9b8, 0xb79a7a, qn));
            let a0 = k.alpha();
            k.set_alpha(a0 * lerp(0.22, 0.10, qn));
            k.poly(&[(wx, wy + wh + 12.0), (wx + ww, wy + wh + 12.0), (wx + ww + w * 0.10, h * 0.86), (wx + w * 0.10 - ww * 0.2, h * 0.86)], m(0xfff3c4, 0xffd98a, qn));
            k.set_alpha(a0);
        }
    });
    if !matches!(part, Part::Front(_)) {
        c.shapes.extend(still.iter().cloned());
    }
    if part == Part::Wall {
        return Vec::new();
    }
    c.save();
    c.translate(rect.min.x, rect.min.y);
    let n = seats.len().max(1);
    let crowd = if n > 5 { 5.0 / n as f32 } else { 1.0 };
    // the birds sit up at the table, big enough to read their faces
    let s = (h * 0.0031).min(w * 0.0024) * crowd.max(0.55) * if n > 5 { 0.9 } else { 1.0 };
    // listeners turn to whoever is speaking
    let speaker_x = seats.iter().position(|q| q.speaking).map(|j| if n <= 5 { w * (0.13 + j as f32 * 0.185) + (5 - n) as f32 * w * 0.0925 } else { w * (0.1 + (j as f32 + 0.5) * 0.8 / n as f32) });
    let xs: Vec<f32> = match part {
        Part::Front(live) if live.len() == seats.len() => live.to_vec(),
        _ => (0..n).map(|j| if n <= 5 { w * (0.13 + j as f32 * 0.185) + (5 - n) as f32 * w * 0.0925 } else { w * (0.1 + (j as f32 + 0.5) * 0.8 / n as f32) }).collect(),
    };
    let mut hits = Vec::new();
    // past five, every other seat steps back and up a little, smaller, so
    // no face hides behind another's: the back row first
    let two_rows = n > 5;
    let mut order: Vec<usize> = (0..seats.len()).filter(|j| two_rows && j % 2 == 1).collect();
    order.extend((0..seats.len()).filter(|j| !two_rows || j % 2 == 0));
    for j in order.into_iter().filter(|_| part == Part::All) {
        let seat = &seats[j];
        let x = xs[j];
        let back = two_rows && j % 2 == 1;
        let (f, s) = if back { (f - h * 0.085, s * 0.86) } else { (f, s) };
        let sp = seat.speaking;
        let dir = match speaker_x {
            Some(sx) if !sp && (sx - x).abs() > 1.0 => if sx > x { 1.0 } else { -1.0 },
            _ => if x < w * 0.5 { 1.0 } else { -1.0 },
        };
        let act = if seat.r.act == Act::Ask { Act::Ask } else if sp { Act::Talk } else if seat.r.act == Act::Rest { Act::Rest } else { Act::Think };
        // whoever is answering stands up to talk
        let lift = if sp { -h * 0.055 + (t * 5.0).sin() * 2.0 } else { 0.0 };
        let k = s * if sp { 1.1 } else { 1.0 } * if seat.r.kind == Kind::Heron { 0.88 } else { 1.0 };
        if lift == 0.0 {
            contact_shadow(c, x, f + h * 0.03, k);
        }
        birds::bird(c, x, f + lift + h * 0.03, k, seat.r.kind, seat.r.plum, Opts { t, id: seat.r.id, act, dir, ..Default::default() });
        if seat.r.act == Act::Ask {
            birds::call_for(c, x, f - s * 96.0, t, seat.r.life.stuck);
        } else if sp {
            c.save();
            c.translate(x + dir * 36.0 * s, f - s * 112.0);
            c.bx(-24.0, -24.0, 48.0, 30.0, 12.0, Color32::WHITE);
            c.poly(&[(-6.0, 5.0), (6.0, 5.0), (-dir * 8.0, 14.0)], Color32::WHITE);
            for q in 0..3 {
                c.ell(-11.0 + q as f32 * 11.0, -9.0 + (t * 6.0 + q as f32).sin() * 2.5, 3.4, 3.4, hx(0x14302e));
            }
            c.restore();
        }
        hits.push((Rect::from_min_size(egui::pos2(rect.min.x + x - 45.0 * s, rect.min.y + f - 100.0 * s), egui::vec2(90.0 * s, 100.0 * s)), j));
    }
    hits.sort_by_key(|h| h.1);
    // two rows of birds, two lines of names: the table's edge is deeper
    // a name line is its type's height and a little air
    let line2 = h * 0.0135 + 15.0 * crowd.max(0.8) * 1.35;
    let band = if two_rows { line2 + h * 0.0135 } else { h * 0.026 };
    c.bx(w * 0.05, f, w * 0.90, band, 6.0, seat_ink(nq).1);
    c.bx(w * 0.05, f + band, w * 0.90, h * 0.02, 3.0, m(0x8f5a35, 0x5d3832, nq));
    for uu in [0.10, 0.88] {
        c.bx(w * uu, f + h * 0.04, 14.0, h * 0.13, 2.0, m(0x7d4a2e, 0x4a2a2a, nq));
    }
    for (j, seat) in seats.iter().enumerate() {
        let x = xs[j];
        if two_rows && j % 2 == 1 {
            let gap = (xs[1] - xs[0]).abs();
            // the back row's names on the edge's second line
            c.label_fit(x, f + line2, &seat_name(&seat.r.name, seats.len()), 15.0 * crowd.max(0.8), seat_ink(nq).0, egui::Align2::CENTER_CENTER, true, gap * 2.0 - 8.0);
            continue;
        }
        c.save();
        c.translate(x + 18.0 * crowd, f - 3.0);
        if j % 2 == 1 {
            c.poly(&[(-20.0, 2.0), (14.0, 2.0), (8.0, -5.0), (-26.0, -5.0)], Color32::WHITE);
        } else {
            c.bx(-8.0, -16.0, 16.0, 18.0, 3.0, seat.r.plum.c);
            c.begin();
            c.arc(10.0, -8.0, 5.0, -1.4, 1.4);
            c.stroke(3.0, seat.r.plum.c, false);
        }
        c.restore();
        // each name keeps to its own seat, with a little air between
        let gap = if seats.len() > 1 { (xs[1] - xs[0]).abs() * if two_rows { 2.0 } else { 1.0 } } else { w * 0.8 };
        // dark ink on the light wood by day, cream on the dark wood at night
        c.label_fit(x, f + h * 0.0135, &seat_name(&seat.r.name, seats.len()), 15.0 * crowd.max(0.8), seat_ink(nq).0, egui::Align2::CENTER_CENTER, true, gap - 8.0);
    }
    if more > 0 {
        // on a dark tag of its own, so it reads on any wall
        let (cx, cy) = (w * 0.93, f - h * 0.06);
        c.bx(cx - 24.0, cy - 15.0, 48.0, 30.0, 15.0, hx(0x2a1606));
        c.label(cx, cy, &format!("+{more}"), 18.0, hx(0xfdf3dc), egui::Align2::CENTER_CENTER, true);
    }
    c.restore();
    hits
}

// ------------------------------------------------------------ Work: the windows

/// Arched windows along a brick wall, one per agent: the agent filter.
pub fn strip(c: &mut Canvas, rect: Rect, rs: &[Resident], filter: Option<usize>, t: f32, nq: f32, keep_right: f32) -> Vec<Hit> {
    let (w, h) = (rect.width(), rect.height());
    let qn = (nq * 14.0).round() / 14.0;
    let n = rs.len().max(1);
    // the windows stay clear of what sits on the bricks at the right
    // (Work's Filter button): centred when they fit, else pushed left
    let cw = 118.0_f32.min((w - 40.0 - keep_right) / n as f32);
    let x0 = ((w - cw * n as f32) / 2.0).min(w - keep_right - cw * n as f32 - 8.0).max(12.0);
    let still = layer("house-strip", format!("{w}x{h}:{qn}"), rect, |k| {
        k.rect(0.0, 0.0, w, h, m(0xd9483b, 0x6f2a38, qn));
        let line = m(0xc03d31, 0x5d2230, qn);
        let (mut y, mut r) = (0.0, 0);
        while y < h {
            let mut x = -20.0 + (r % 2) as f32 * 22.0;
            while x < w + 40.0 {
                k.begin();
                k.rect_path(x, y, 44.0, 18.0);
                k.stroke_closed(2.0, line);
                x += 44.0;
            }
            y += 18.0;
            r += 1;
        }
    });
    c.shapes.extend(still.iter().cloned());
    // the windows and their birds move at a calm ten steps a second, so
    // between steps the drawn shapes are reused rather than drawn again
    let qt = (t * 10.0).floor() / 10.0;
    let who: String = rs.iter().map(|a| format!("{}:{:?}:{}:{}:{:?}:{:?};", a.id, a.act, a.place, a.paused, a.kind, a.plum)).collect();
    let birds = layer("house-strip-birds", format!("{w}x{h}:{qn}:{qt}:{filter:?}:{who}"), rect, |c| {
        for (i, a) in rs.iter().enumerate() {
            let (x, ww, y, hh) = (x0 + i as f32 * cw + 6.0, cw - 12.0, 16.0, h - 26.0);
            let off = filter.is_some_and(|f| f != i);
            c.bx4(x - 4.0, y - 4.0, ww + 8.0, hh + 14.0, [ww / 2.0, ww / 2.0, 4.0, 4.0], if filter == Some(i) { hx(0xffcf6b) } else { m(0xfff8ea, 0xd9b99a, nq) });
            c.save();
            c.begin();
            c.round_rect_path(x, y, ww, hh, [ww / 2.0, ww / 2.0, 0.0, 0.0]);
            c.clip();
            let day = PLACES[a.place % 9].2;
            let asleep = a.act == Act::Rest && (a.paused || nq > 0.5);
            let act = if a.act == Act::Rest && !asleep { Act::Idle } else { a.act };
            c.rect(x, y, ww, hh, if asleep { m(0x51617a, 0x241f45, nq) } else { mix(hx(day), mix(hx(day), hx(0xffb84d), 0.35), nq) });
            let s = hh * 0.0086;
            birds::bird(c, x + ww * 0.42, y + hh + hh * if a.kind == Kind::Heron { 0.30 } else { 0.18 }, s, a.kind, a.plum, Opts { t: qt, id: a.id, act, dir: 1.0, ..Default::default() });
            if off {
                c.rect(x, y, ww, hh, crate::theme::rgba(20, 30, 40, 140));
            }
            c.restore();
            if a.act == Act::Ask {
                birds::call_for(c, x + ww * 0.78, y + 34.0, qt, a.life.stuck);
            }
        }
    });
    c.shapes.extend(birds.iter().cloned());
    let mut hits = Vec::new();
    for i in 0..rs.len() {
        let (x, ww, y, hh) = (x0 + i as f32 * cw + 6.0, cw - 12.0, 16.0, h - 26.0);
        hits.push((Rect::from_min_size(egui::pos2(rect.min.x + x, rect.min.y + y), egui::vec2(ww, hh)), i));
    }
    hits
}

// ------------------------------------------------------------ Library: the shelf

#[cfg(test)]
mod light_tests {
    use super::*;
    use crate::theme::contrast;

    /// The words drawn on the scene keep their contrast at every minute of
    /// the day, as the sky goes round.
    #[test]
    fn words_on_the_scene_read_at_every_hour() {
        for min in (0..1440).step_by(5) {
            let nq = crate::daylight::sky_at(min as f32).night;
            for q in [nq, (nq * 14.0).round() / 14.0] {
                let (ink, wood) = seat_ink(q);
                assert!(contrast(ink, wood) >= 4.5, "seat names at {min}: {:.2}", contrast(ink, wood));
                let tag = m(0xffffff, 0xfff3d6, q);
                assert!(contrast(hx(0x1c2b2a), tag) >= 4.5, "room names at {min}");
            }
        }
        assert!(contrast(hx(0xfdf3dc), hx(0x2a1606)) >= 4.5, "the +more tag");
    }

    /// The panels only ever use the two tested palettes: By the clock is
    /// Day from 07:00 to 18:00 and Evening otherwise, whatever the sky.
    #[test]
    fn by_the_clock_the_panels_switch_once_each_way() {
        let a = crate::theme::Appearance::Clock;
        let mut flips = 0;
        let mut last = None;
        for min in (0..1440).step_by(10) {
            crate::daylight::set_clock(Some(min as f32));
            let d = a.wants_dark(None);
            if last.is_some_and(|l| l != d) {
                flips += 1;
            }
            last = Some(d);
        }
        crate::daylight::set_clock(None);
        assert_eq!(flips, 2);
    }

    fn life_resident(life: Life, place: usize) -> Resident {
        Resident { name: "Rook".into(), kind: Kind::Rook, plum: birds::plumage(0), seed: 0, palette: 0, place, act: Act::Work, done: None, id: 0.3, paused: false, life }
    }

    /// Any room shows any activity: each one draws something of its own in
    /// every room, whatever the furniture.
    #[test]
    fn every_room_shows_every_activity() {
        use crate::activity::Doing;
        let all = [Doing::Read, Doing::Write, Doing::Run, Doing::Web, Doing::Think, Doing::Wait, Doing::Speak];
        for place in 0..9 {
            let plain = {
                let mut c = Canvas::new();
                agent_room(&mut c, Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(700.0, 500.0)), &life_resident(Life::default(), place), 1.0, 0.0);
                c.shapes.len()
            };
            for d in all {
                let mut c = Canvas::new();
                agent_room(&mut c, Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(700.0, 500.0)), &life_resident(Life { doing: Some(d), ..Default::default() }, place), 1.0, 0.0);
                assert_ne!(c.shapes.len(), plain, "{d:?} in room {place} looks like plain work");
            }
        }
    }

    /// The shelf shows the real count up to what fits, and nothing at none;
    /// the tray and the window are there only when there is something to open.
    #[test]
    fn the_shelf_tray_and_window_follow_what_is_true() {
        let r0 = life_resident(Life::default(), 1);
        assert_eq!(spots(&r0, 700.0, 500.0), Spots::default());
        let r = life_resident(Life { shelf: 4, tray: true, web: true, ..Default::default() }, 3);
        let s = spots(&r, 700.0, 500.0);
        assert!(s.shelf.is_some() && s.tray.is_some() && s.window.is_some());
        let count = |n: u32| {
            let mut c = Canvas::new();
            shelf_of_jobs(&mut c, n, 0.0, 0.0, 700.0, 500.0, 0.0);
            c.shapes.len()
        };
        assert_eq!(count(0), 0);
        assert!(count(5) > count(4), "one spine more for one job more");
        assert_eq!(count(5000), count(10_000), "past what fits the shelves stay full");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn res(n: usize, act: Act) -> Vec<Resident> {
        (0..n)
            .map(|i| Resident { name: format!("A{i}"), kind: Kind::ALL[i % 8], plum: birds::plumage(i), seed: i as u64, palette: i, place: i % 9, act, done: None, id: i as f32, paused: false, life: Default::default() })
            .collect()
    }

    #[test]
    fn roles_find_their_rooms() {
        assert_eq!(guess_place("Writer", 0), DESK);
        assert_eq!(guess_place("Researcher", 0), LIBRARY);
        assert_eq!(guess_place("Code reviewer", 0), STUDY);
        assert_eq!(guess_place("Builds web apps", 0), WORKSHOP);
        assert_eq!(guess_place("Designer", 0), STUDIO);
        assert_eq!(guess_place("Plans the week", 0), ATTIC);
        assert_eq!(guess_place("", 4), LOUNGE);
    }

    #[test]
    fn the_house_grows_a_floor_for_every_three_and_scrolls_past_nine() {
        let nine = house_layout(800.0, 600.0, 9, false);
        assert_eq!(nine.floors, 3);
        assert_eq!(nine.height, 600.0);
        let twelve = house_layout(800.0, 600.0, 12, false);
        assert_eq!(twelve.floors, 4);
        assert!((twelve.height - 600.0 - nine.rh).abs() < 0.01);
        assert_eq!(house_layout(800.0, 600.0, 2, false).floors, 1);
    }

    #[test]
    fn smoke_counts_who_works() {
        let mut r = res(6, Act::Rest);
        assert_eq!(smoke_puffs(&r), 0, "a resting house has a cold chimney");
        r[1].act = Act::Work;
        r[4].act = Act::Think;
        r[5].act = Act::Ask;
        assert_eq!(smoke_puffs(&r), 2);
        let mut c = Canvas::new();
        home(&mut c, Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 640.0)), 640.0, &HomeScene { residents: &r, min_rooms: 0, t: 3.0, nq: 0.0, sel: None, letter: None, shift: None, visible: Rect::EVERYTHING, weather: Default::default() });
        assert_eq!(c.labels.len(), 6, "every room has its name tag");
    }

    #[test]
    fn no_progress_draws_no_stacks() {
        // a desk with nothing finished shows no paper pile
        let mut a = Canvas::new();
        room_live(&mut a, DESK, 0.0, 0.0, 200.0, 150.0, 1.0, None, Act::Think);
        assert!(a.shapes.is_empty(), "nothing to count, nothing drawn");
        let mut b = Canvas::new();
        room_live(&mut b, DESK, 0.0, 0.0, 200.0, 150.0, 1.0, Some(0.5), Act::Think);
        assert_eq!(b.shapes.len(), 4, "half of 8 sheets");
    }

    #[test]
    fn a_group_room_seats_two_to_twelve() {
        for n in [2, 5, 9] {
            let r = res(n, Act::Think);
            let seats: Vec<Seat> = r.iter().enumerate().map(|(i, r)| Seat { r, speaking: i == 1 }).collect();
            let mut c = Canvas::new();
            let hits = group(&mut c, Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(700.0, 520.0)), &seats, 0, 1.0, 0.0);
            assert_eq!(hits.len(), n);
            for w in hits.windows(2) {
                assert!(w[1].0.center().x - w[0].0.center().x > 30.0, "{n} seats are apart");
            }
            assert!(hits.iter().all(|h| h.0.min.x >= 0.0 && h.0.max.x <= 700.0), "{n} seats fit");
        }
    }
}
