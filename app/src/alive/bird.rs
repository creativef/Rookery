//! A bird with a body: the mockup's `Bird` (birds3d.js), part for part and
//! number for number, plus the two kinds the mockup didn't model (the crest
//! and the kiwi), made the same way. Every pose is driven by springs, so it
//! squashes, overshoots and settles on its own.

use super::math::{clamp, lerp, lin, smooth, v3, V3};
use super::mesh;
use super::scene::{self, Mat, Model, HEMI};
use crate::birds::Kind;
use std::f32::consts::PI;

/// What a bird wears. Saved with the agent; unknown words fall back to none.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Outfit {
    #[default]
    None,
    /// A pencil behind the ear and a red scarf.
    Pencil,
    Glasses,
    Bow,
    /// A hard hat.
    Hat,
    Scarf,
    Apron,
    /// A headband.
    Band,
    Cap,
    Beret,
}

impl Outfit {
    pub const ALL: [Outfit; 10] = [Outfit::None, Outfit::Pencil, Outfit::Glasses, Outfit::Bow, Outfit::Hat, Outfit::Scarf, Outfit::Apron, Outfit::Band, Outfit::Cap, Outfit::Beret];
    pub fn key(self) -> &'static str {
        match self {
            Outfit::None => "none",
            Outfit::Pencil => "pencil",
            Outfit::Glasses => "glasses",
            Outfit::Bow => "bow",
            Outfit::Hat => "hat",
            Outfit::Scarf => "scarf",
            Outfit::Apron => "apron",
            Outfit::Band => "band",
            Outfit::Cap => "cap",
            Outfit::Beret => "beret",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Outfit::None => "Nothing",
            Outfit::Pencil => "Pencil and scarf",
            Outfit::Glasses => "Glasses",
            Outfit::Bow => "Bow tie",
            Outfit::Hat => "Hard hat",
            Outfit::Scarf => "Scarf",
            Outfit::Apron => "Apron",
            Outfit::Band => "Headband",
            Outfit::Cap => "Cap",
            Outfit::Beret => "Beret",
        }
    }
    pub fn from_key(k: &str) -> Option<Outfit> {
        Outfit::ALL.iter().copied().find(|o| o.key() == k)
    }
}

/// Everything about how a bird looks.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    pub kind: Kind,
    /// Body, shade and belly (sRGB hex).
    pub c: u32,
    pub d: u32,
    pub b: u32,
    pub outfit: Outfit,
    /// Resting lid height and lid tilt: sleepy or bright, stern or kind.
    pub mood: [f32; 2],
}

/// What a bird is doing, each drawn with its whole body.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Pose {
    #[default]
    Work,
    Read,
    Build,
    Think,
    Talk,
    Tea,
    Sleep,
    Fly,
    Ask,
    Yay,
    Sad,
}

const N: usize = 17;
// the springs, by name
const Y: usize = 0;
const SQ: usize = 1;
const LEAN: usize = 2;
const YAW: usize = 3;
const ROLL: usize = 4;
const HY: usize = 5;
const HP: usize = 6;
const HR: usize = 7;
const WL: usize = 8;
const WR: usize = 9;
const WFL: usize = 10;
const WFR: usize = 11;
const LID: usize = 12;
const JAW: usize = 13;
const EX: usize = 14;
const EY: usize = 15;
const TAIL: usize = 16;

fn stiffness(k: usize) -> f32 {
    match k {
        EX | EY | SQ => 260.0,
        LID => 320.0,
        JAW => 500.0,
        WL | WR => 210.0,
        Y => 330.0,
        _ => 95.0,
    }
}
fn damping(k: usize) -> f32 {
    match k {
        TAIL => 5.0,
        SQ => 12.0,
        _ => stiffness(k).sqrt() * 1.28,
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Spring {
    pub x: f32,
    pub v: f32,
}

/// Where the pointer is, seen from the bird (-1 to 1 each way), and how much
/// it cares (0 to 1).
#[derive(Clone, Copy, Debug)]
pub struct Gaze {
    pub x: f32,
    pub y: f32,
    pub k: f32,
}

struct Eye {
    p: usize,
    l: usize,
    s: f32,
}

/// Things a bird can hold.
#[derive(Clone, Copy, Debug)]
pub struct Held {
    pub book: usize,
    pub pad: usize,
    pub pen: usize,
    pub mug: usize,
    pub hammer: usize,
}

pub struct Bird {
    pub look: Look,
    pub model: Model,
    pub body: usize,
    feet: usize,
    tail: usize,
    pub w: [usize; 2],
    pub head: usize,
    eyes: [Eye; 2],
    jaw: usize,
    crest: usize,
    tag: Option<usize>,
    pub held: Held,
    pub s: [Spring; N],
    pub act: Pose,
    pub t0: f32,
    blink: f32,
    seed: u32,
    pub poke: f32,
    /// Calm: held in its pose without bounce, but it still breathes,
    /// blinks and glances (only the Mac's Reduce Motion stops those).
    pub gentle: bool,
    /// Extra turn while flying.
    pub face: f32,
    /// How far a happy leap comes forward.
    pub leap: f32,
    /// A number per bird so they don't move in step.
    pub i: f32,
    /// Its own tempo: the chick quick, the owl slow.
    pub speed: f32,
}

fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}

fn fmat(hex: u32) -> Mat {
    Mat::of(hex, 0.62).feather(0.32)
}

impl Bird {
    pub fn new(look: Look, i: f32) -> Bird {
        let a = look;
        let (cc, dd, bb) = (lin(a.c), lin(a.d), lin(a.b));
        let k = a.kind;
        let hn = k == Kind::Heron;
        let kiwi = k == Kind::Kiwi;
        let mut m = Model::new();
        let root = 0;
        let fur = Mat { vcol: true, ..Mat::of(0xffffff, 0.62).feather(0.32) };
        let dark = fmat(a.d);
        let main = fmat(a.c);
        let org = Mat::of(0xff9a2e, 0.4);
        let blk = Mat::of(0x12131c, 0.12);
        let wht = Mat::of(0xffffff, 0.18);
        let bd = m.group(Some(root), V3::default());
        let slim = if hn { 0.86 } else if kiwi { 1.06 } else { 1.0 };
        let key = format!("{:?}:{:06x}:{:06x}:{:06x}", k, a.c, a.d, a.b);
        // body: a pear, shaded underneath, with a pale belly
        let body_geo = scene::shape(&format!("body:{key}"), || {
            mesh::painted(
                0.43,
                |x, y, z| {
                    let kk = 1.0 + 0.17 * -y - 0.10 * y * y;
                    v3(x * kk * slim, y * 1.04, z * kk * if z < 0.0 { 1.1 } else { 0.98 } * slim)
                },
                |x, y, z| {
                    let c = cc.lerp(dd, smooth(0.15, -0.95, y) * 0.55);
                    let mm = smooth(0.30, 0.44, z - 0.42 * x * x - 0.30 * (y - 0.05) * (y - 0.05));
                    c.lerp(bb, mm)
                },
            )
        });
        m.mesh(bd, body_geo, fur, v3(0.0, 0.53, 0.0));
        // chest ruffle
        for q in 0..5 {
            let q = q as f32 - 2.0;
            let b = m.ball(bd, fmat(a.b), q * 0.085, 0.80 - q.abs() * 0.012, 0.31 - q.abs() * 0.035, 0.06, 0.095, 0.04);
            m.rot(b, 0.35, 0.0, q * -0.18);
        }
        // feet
        let feet = m.group(Some(root), V3::default());
        for s in [-1.0f32, 1.0] {
            m.tube(feet, org, s * 0.16, 0.10, 0.02, 0.03, 0.18);
            for q in -1..2 {
                let q = q as f32;
                let t = m.ball(feet, org, s * 0.16 + q * 0.065, 0.028, 0.115 - q.abs() * 0.02, 0.034, 0.026, 0.09);
                m.ry(t, q * 0.45);
            }
        }
        // tail (a kiwi has none)
        let tail = m.group(Some(bd), v3(0.0, 0.34, -0.38));
        if !kiwi {
            for q in -1..2 {
                let qf = q as f32;
                let f = m.ball(tail, if q != 0 { dark } else { main }, qf * 0.09, 0.05, -0.17, 0.075, 0.04, 0.24);
                m.rot(f, 0.35, qf * -0.38, 0.0);
            }
        }
        // wings: layered feathers (a kiwi's are small and tucked)
        let wing_k = if kiwi { 0.55 } else { 1.0 };
        let mut w = [0usize; 2];
        for (wi, s) in [-1.0f32, 1.0].into_iter().enumerate() {
            let g = m.group(Some(bd), v3(s * 0.385 * slim, 0.74 - if kiwi { 0.12 } else { 0.0 }, 0.02));
            let fs: [(f32, f32, f32, f32, f32, f32, Mat); 4] = [
                (0.0, -0.17, 0.02, 0.075, 0.24, 0.17, main),
                (0.012, -0.27, -0.05, 0.062, 0.24, 0.13, dark),
                (0.022, -0.33, -0.12, 0.05, 0.22, 0.10, main),
                (0.03, -0.36, -0.19, 0.04, 0.19, 0.075, dark),
            ];
            for (x, y, z, a1, b1, c1, mt) in fs {
                let f = m.ball(g, mt, s * x * wing_k, y * wing_k, z * wing_k, a1 * wing_k, b1 * wing_k, c1 * wing_k);
                m.rx(f, 0.28);
            }
            w[wi] = g;
        }
        // head
        let hy = if hn { 1.30 } else if kiwi { 0.92 } else { 1.03 };
        if hn {
            let nk = m.tube(bd, main, 0.0, 1.0, 0.06, 0.115, 0.42);
            m.rx(nk, 0.08);
        }
        let hd = m.group(Some(bd), v3(0.0, hy, 0.05 + if kiwi { 0.08 } else { 0.0 }));
        let r = if hn { 0.285 } else if kiwi { 0.31 } else { 0.365 };
        let head_geo = scene::shape(&format!("head:{key}"), || {
            mesh::painted(
                r,
                |x, y, z| v3(x * 1.05, y * 0.95, z * 0.98),
                |x, y, z| {
                    let mut c = cc.lerp(dd, smooth(0.1, -1.0, y) * 0.35);
                    match k {
                        Kind::Puffin => c = c.lerp(bb, smooth(0.12, 0.2, z - 0.55 * (y - 0.1).max(0.0) - 0.12)),
                        Kind::Owl => {
                            for s in [-1.0f32, 1.0] {
                                let rr = ((x - s * 0.42).powi(2) + (y - 0.05).powi(2)).sqrt();
                                if z > 0.0 {
                                    c = c.lerp(bb, smooth(0.52, 0.44, rr));
                                }
                            }
                        }
                        Kind::Parrot | Kind::Crest => {
                            for s in [-1.0f32, 1.0] {
                                let rr = ((x - s * 0.5).powi(2) + (y + 0.02).powi(2)).sqrt();
                                if z > 0.0 {
                                    c = c.lerp(bb, smooth(0.40, 0.33, rr) * 0.9);
                                }
                            }
                        }
                        Kind::Chick | Kind::Kiwi => c = c.lerp(bb, smooth(0.5, 0.95, z - 0.3 * y) * 0.5),
                        _ => {}
                    }
                    c
                },
            )
        });
        m.mesh(hd, head_geo, fur, V3::default());
        // eyes with lids
        let er = match k {
            Kind::Owl => 0.138,
            Kind::Heron => 0.094,
            Kind::Kiwi => 0.098,
            _ => 0.118,
        };
        let ex = match k {
            Kind::Owl => 0.152,
            Kind::Heron => 0.115,
            Kind::Kiwi => 0.13,
            _ => 0.148,
        };
        let ez = r * 0.80;
        let lid_mat = Mat::of(if k == Kind::Puffin { a.c } else { a.d }, 0.6);
        let eye = |m: &mut Model, s: f32| {
            let g = m.group(Some(hd), v3(s * ex, 0.05, ez));
            m.ry(g, s * 0.24);
            m.ball(g, wht, 0.0, 0.0, 0.0, er, er * 1.08, er * 0.9);
            let p = m.group(Some(g), V3::default());
            m.ball(p, blk, 0.0, 0.0, er * 0.66, er * 0.62, er * 0.68, er * 0.30);
            m.ball(p, Mat::of(0xffffff, 0.62).glow(0xffffff, 0.9), er * 0.20, er * 0.27, er * 0.93, er * 0.19, er * 0.19, er * 0.08);
            m.ball(p, Mat::of(0xffffff, 0.62).glow(0xffffff, 0.5), -er * 0.22, -er * 0.22, er * 0.92, er * 0.09, er * 0.09, er * 0.05);
            let l = m.mesh(g, HEMI, lid_mat, V3::default());
            m.nodes[l].scale = v3(er * 1.09, er * 1.17, er * 1.09);
            Eye { p, l, s }
        };
        let eyes = [eye(&mut m, -1.0), eye(&mut m, 1.0)];
        // cheeks
        if k != Kind::Puffin {
            for s in [-1.0f32, 1.0] {
                let b = m.ball(hd, Mat::of(0xff8f8a, 0.8), s * r * 0.70, -0.085, r * 0.68, 0.05, 0.034, 0.02);
                m.ry(b, s * 0.8);
            }
        }
        // beak
        let bk = m.group(Some(hd), v3(0.0, if k == Kind::Parrot { -0.10 } else { -0.045 }, r * 0.90));
        let jaw = m.group(Some(bk), V3::default());
        let pt = |m: &mut Model, mt: Mat, z: f32, rr: f32, h: f32, sy: f32, p: usize, y: f32, sx: f32| {
            let o = m.cone(p, mt, 0.0, y, z, rr, h);
            m.rx(o, PI / 2.0);
            m.nodes[o].scale = v3(rr * sx, h, rr * sy);
            o
        };
        match k {
            Kind::Puffin => {
                pt(&mut m, Mat::of(0xff5a26, 0.3), 0.11, 0.125, 0.30, 1.15, bk, 0.02, 0.72);
                pt(&mut m, Mat::of(0xffd04a, 0.3), 0.03, 0.135, 0.12, 1.12, bk, 0.02, 0.74);
                pt(&mut m, Mat::of(0xd13d12, 0.3), 0.08, 0.085, 0.22, 0.6, jaw, -0.055, 0.8);
            }
            Kind::Heron => {
                pt(&mut m, Mat::of(0xffc23a, 0.3), 0.24, 0.062, 0.56, 0.8, bk, 0.005, 1.0);
                pt(&mut m, Mat::of(0xdd9014, 0.3), 0.21, 0.045, 0.48, 0.6, jaw, -0.035, 1.0);
            }
            Kind::Kiwi => {
                // a long thin bill, tipped down a little
                let o = pt(&mut m, Mat::of(0xe9c07a, 0.35), 0.26, 0.04, 0.52, 0.85, bk, -0.01, 1.0);
                m.nodes[o].rot.x = PI / 2.0 + 0.22;
                let j = pt(&mut m, Mat::of(0xc99a52, 0.35), 0.22, 0.03, 0.44, 0.6, jaw, -0.045, 1.0);
                m.nodes[j].rot.x = PI / 2.0 + 0.22;
            }
            Kind::Parrot => {
                let mm = Mat::of(0x3b3542, 0.22);
                m.ball(bk, mm, 0.0, 0.02, 0.03, 0.10, 0.115, 0.13);
                let h = m.cone(bk, mm, 0.0, -0.075, 0.115, 0.052, 0.17);
                m.rx(h, PI - 0.35);
                m.ball(jaw, Mat::of(0x5a5262, 0.3), 0.0, -0.075, 0.02, 0.065, 0.05, 0.075);
            }
            Kind::Owl => {
                let h = m.cone(bk, org, 0.0, -0.03, 0.05, 0.062, 0.17);
                m.rx(h, PI - 0.5);
                m.ball(jaw, Mat::of(0xd97a14, 0.4), 0.0, -0.06, 0.01, 0.038, 0.03, 0.04);
            }
            _ => {
                let s = if k == Kind::Chick { 0.75 } else { 1.0 };
                pt(&mut m, Mat::of(0xffc23a, 0.3), 0.10 * s, 0.085 * s, 0.29 * s, 0.8, bk, 0.012, 1.0);
                pt(&mut m, Mat::of(0xdd9014, 0.3), 0.08 * s, 0.066 * s, 0.22 * s, 0.6, jaw, -0.035 * s, 1.0);
            }
        }
        // crest or ears
        let cr = m.group(Some(hd), v3(0.0, r * 0.80, 0.0));
        let tuft = |m: &mut Model, mt: Mat, x: f32, z: f32, rx: f32, rz: f32, l: f32, w: f32| {
            let g = m.group(Some(cr), v3(x, 0.0, z));
            m.rot(g, rx, 0.0, rz);
            m.ball(g, mt, 0.0, l * 0.75, 0.0, w, l, w * 0.7);
        };
        match k {
            Kind::Rook => {
                tuft(&mut m, main, 0.0, -0.02, -0.75, 0.0, 0.15, 0.06);
                tuft(&mut m, dark, -0.06, -0.07, -1.05, 0.25, 0.13, 0.05);
                tuft(&mut m, dark, 0.06, -0.07, -1.05, -0.25, 0.13, 0.05);
            }
            Kind::Chick => {
                tuft(&mut m, dark, -0.03, 0.0, -0.1, 0.45, 0.10, 0.028);
                tuft(&mut m, main, 0.02, 0.0, 0.1, -0.25, 0.13, 0.03);
                tuft(&mut m, dark, 0.05, -0.02, -0.3, -0.75, 0.08, 0.026);
            }
            Kind::Parrot => {
                tuft(&mut m, main, 0.0, 0.05, -0.35, 0.0, 0.17, 0.06);
                tuft(&mut m, dark, 0.0, -0.03, -0.75, 0.0, 0.18, 0.06);
                tuft(&mut m, main, 0.0, -0.12, -1.1, 0.0, 0.15, 0.055);
            }
            Kind::Crest => {
                // a tall fan of a crest, the crest's whole point
                tuft(&mut m, main, 0.0, 0.06, -0.15, 0.0, 0.24, 0.06);
                tuft(&mut m, dark, -0.05, 0.0, -0.45, 0.32, 0.25, 0.055);
                tuft(&mut m, dark, 0.05, 0.0, -0.45, -0.32, 0.25, 0.055);
                tuft(&mut m, main, 0.0, -0.06, -0.62, 0.0, 0.27, 0.06);
                tuft(&mut m, dark, 0.0, -0.13, -1.0, 0.0, 0.2, 0.05);
            }
            Kind::Heron => {
                tuft(&mut m, dark, 0.0, -0.05, -1.45, 0.12, 0.25, 0.03);
                tuft(&mut m, dark, 0.03, -0.08, -1.65, -0.15, 0.20, 0.026);
            }
            Kind::Owl => {
                for s in [-1.0f32, 1.0] {
                    let c = m.cone(cr, if s < 0.0 { main } else { dark }, s * 0.215, -0.02, -0.01, 0.10, 0.27);
                    m.rz(c, -s * 0.42);
                    let n = m.cone(cr, Mat::of(a.b, 0.62), s * 0.213, -0.03, 0.03, 0.055, 0.18);
                    m.rz(n, -s * 0.42);
                }
            }
            _ => {}
        }
        // outfits
        let red = Mat::of(0xe8392c, 0.55);
        let yel = Mat::of(0xffcf33, 0.45);
        let ink = Mat::of(0x232a44, 0.4);
        let mut tag = None;
        match a.outfit {
            Outfit::Pencil => {
                let p = m.group(Some(hd), v3(r * 0.98, 0.12, -0.02));
                m.rot(p, 1.25, 0.0, -0.12);
                m.tube(p, yel, 0.0, 0.0, 0.0, 0.026, 0.40);
                m.cone(p, Mat::of(0xffe2b5, 0.62), 0.0, 0.235, 0.0, 0.026, 0.07);
                m.tube(p, Mat::of(0xff8fa3, 0.62), 0.0, -0.215, 0.0, 0.027, 0.045);
                let t = m.mesh(bd, scene::torus(0.325, 0.055, 12, 40, PI * 2.0), red, v3(0.0, 0.82, 0.02));
                m.rx(t, 1.45);
                let e = m.ball(bd, red, 0.13, 0.71, 0.40, 0.055, 0.12, 0.03);
                m.rz(e, 0.2);
            }
            Outfit::Glasses => {
                let g = Mat::of(0xe8392c, 0.25);
                for s in [-1.0f32, 1.0] {
                    let t = m.mesh(hd, scene::torus(0.142, 0.016, 10, 36, PI * 2.0), g, v3(s * 0.150, 0.05, ez + 0.085));
                    m.ry(t, s * 0.20);
                }
                let b = m.tube(hd, g, 0.0, 0.07, ez + 0.10, 0.013, 0.07);
                m.rz(b, 1.57);
            }
            Outfit::Bow => {
                for s in [-1.0f32, 1.0] {
                    let c = m.cone(bd, ink, s * 0.095, 0.79, 0.37, 0.075, 0.15);
                    m.rz(c, s * 1.57);
                    m.nodes[c].scale.z = 0.045;
                }
                m.ball(bd, red, 0.0, 0.79, 0.385, 0.04, 0.04, 0.03);
            }
            Outfit::Hat => {
                let g = m.group(Some(hd), v3(0.0, r * 0.52, -0.02));
                m.rx(g, -0.10);
                let h = m.mesh(g, HEMI, yel, V3::default());
                m.nodes[h].scale = v3(0.335, 0.27, 0.335);
                m.ball(g, yel, 0.0, 0.005, 0.06, 0.375, 0.025, 0.40);
                m.cube(g, Mat::of(0xff9d1f, 0.45), 0.0, 0.17, -0.02, 0.07, 0.23, 0.46);
                m.nodes[cr].visible = false;
                let t = m.ball(g, main, 0.0, 0.08, -0.34, 0.07, 0.17, 0.05);
                m.rx(t, -0.8);
            }
            Outfit::Scarf => {
                let sm = Mat::of(0xff7043, 0.9).feather(2.0);
                let t = m.mesh(bd, scene::torus(0.17, 0.075, 14, 36, PI * 2.0), sm, v3(0.0, 0.93, 0.05));
                m.rx(t, 1.5);
                let g = m.group(Some(bd), v3(0.14, 0.90, 0.17));
                m.ball(g, sm, 0.0, -0.17, 0.02, 0.07, 0.19, 0.035);
                for q in 0..2 {
                    m.ball(g, Mat::of(0xfff1d8, 0.62), 0.0, -0.13 - q as f32 * 0.11, 0.045, 0.066, 0.02, 0.022);
                }
                tag = Some(g);
            }
            Outfit::Apron => {
                let am = Mat::of(0xffffff, 0.8);
                m.ball(bd, am, 0.0, 0.45, 0.20, 0.30, 0.30, 0.27);
                let q = m.cube(bd, Mat::of(0x5aa7ec, 0.62), 0.0, 0.47, 0.462, 0.20, 0.12, 0.02);
                m.rx(q, 0.05);
                let t = m.mesh(bd, scene::torus(0.40, 0.022, 8, 40, PI * 2.0), am, v3(0.0, 0.55, 0.0));
                m.rx(t, 1.57);
            }
            Outfit::Band => {
                let t = m.mesh(hd, scene::torus(r * 0.93, 0.03, 10, 44, PI * 2.0), Mat::of(0xffcf33, 0.5), v3(0.0, 0.17, 0.0));
                m.rx(t, 1.40);
                m.nodes[t].scale = v3(1.05, 1.0, 1.0);
            }
            Outfit::Cap => {
                let g = m.group(Some(hd), v3(0.0, r * 0.62, 0.0));
                m.rx(g, -0.12);
                m.ball(g, Mat::of(0x1d3f91, 0.6), 0.0, 0.055, -0.02, 0.30, 0.115, 0.29);
                m.tube(g, Mat::of(0x13296a, 0.6), 0.0, -0.01, 0.0, 0.265, 0.08);
                let v = m.ball(g, Mat::of(0x13182c, 0.2), 0.0, -0.035, 0.25, 0.20, 0.02, 0.12);
                m.rx(v, 0.25);
                m.ball(g, yel, 0.0, 0.03, 0.265, 0.045, 0.04, 0.02);
                m.nodes[cr].pos.z = -0.16;
                m.nodes[cr].pos.y = r * 0.5;
            }
            Outfit::Beret => {
                let g = m.group(Some(hd), v3(-0.07, r * 0.80, -0.03));
                m.rz(g, 0.32);
                m.ball(g, Mat::of(0xe23a63, 0.85), 0.0, 0.03, 0.0, 0.29, 0.10, 0.28);
                m.tube(g, Mat::of(0xe23a63, 0.85), 0.0, 0.14, 0.0, 0.018, 0.07);
                m.nodes[cr].visible = false;
            }
            Outfit::None => {}
        }
        // things to hold, hidden until a pose needs them
        let book = m.group(Some(bd), v3(0.0, 0.58, 0.60));
        m.rx(book, -1.05);
        for s in [-1.0f32, 1.0] {
            let b = m.cube(book, Mat::of(0xe8392c, 0.62), s * 0.115, 0.0, 0.0, 0.23, 0.02, 0.30);
            m.rz(b, s * 0.22);
            let p = m.cube(book, Mat::of(0xffffff, 0.62), s * 0.108, 0.018, 0.0, 0.20, 0.025, 0.27);
            m.rz(p, s * 0.22);
        }
        let pad = m.group(Some(bd), v3(-0.06, 0.55, 0.60));
        m.rx(pad, -0.95);
        m.cube(pad, Mat::of(0xffcf33, 0.62), 0.0, 0.0, 0.0, 0.31, 0.025, 0.36);
        m.cube(pad, Mat::of(0xffffff, 0.62), 0.0, 0.02, 0.02, 0.33, 0.015, 0.38);
        m.cube(pad, Mat::of(0x8792a8, 0.3), 0.0, 0.03, -0.2, 0.13, 0.03, 0.05);
        let pen = m.group(Some(w[1]), v3(-0.06, -0.52, -0.02));
        m.rx(pen, 0.9);
        m.tube(pen, Mat::of(0xffcf33, 0.62), 0.0, 0.0, 0.0, 0.022, 0.32);
        let nib = m.cone(pen, Mat::of(0xffe2b5, 0.62), 0.0, -0.19, 0.0, 0.022, 0.06);
        m.rx(nib, PI);
        m.tube(pen, Mat::of(0xff8fa3, 0.62), 0.0, 0.17, 0.0, 0.023, 0.04);
        let mug = m.group(Some(bd), v3(0.30, 0.62, 0.42));
        m.tube(mug, Mat::of(0xffffff, 0.3), 0.0, 0.0, 0.0, 0.075, 0.13);
        m.tube(mug, Mat::of(0x7a4320, 0.62), 0.0, 0.06, 0.0, 0.062, 0.02);
        m.mesh(mug, scene::torus(0.045, 0.014, 8, 18, PI * 2.0), Mat::of(0xffffff, 0.3), v3(0.09, 0.0, 0.0));
        let hammer = m.group(Some(w[1]), v3(0.05, -0.40, 0.10));
        m.rx(hammer, 1.2);
        m.tube(hammer, Mat::of(0xd59a62, 0.62), 0.0, 0.10, 0.0, 0.022, 0.36);
        m.cube(hammer, Mat::of(0xe8392c, 0.3), 0.0, 0.28, 0.0, 0.09, 0.09, 0.22);
        for g in [book, pad, pen, mug, hammer] {
            m.nodes[g].visible = false;
        }
        let mut s = [Spring::default(); N];
        s[SQ].x = 1.0;
        let seed = hash((i * 1000.0) as u32 ^ a.c);
        Bird {
            look,
            model: m,
            body: bd,
            feet,
            tail,
            w,
            head: hd,
            eyes,
            jaw,
            crest: cr,
            tag,
            held: Held { book, pad, pen, mug, hammer },
            s,
            act: Pose::Work,
            t0: 0.0,
            blink: 1.0 + (seed % 1000) as f32 / 1000.0 * 3.0,
            gentle: false,
            seed,
            poke: 0.0,
            face: 0.0,
            leap: 4.2,
            i,
            speed: tempo(k),
        }
    }

    pub fn set(&mut self, a: Pose, t: f32) {
        if self.act != a {
            self.act = a;
            self.t0 = t;
        }
    }

    fn rand(&mut self) -> f32 {
        self.seed = hash(self.seed.wrapping_add(0x9e3779b9));
        (self.seed % 10_000) as f32 / 10_000.0
    }

    /// Where every spring wants to be at time `t` for the current pose.
    pub fn targets(&self, t: f32, look: Option<Gaze>) -> [f32; N] {
        let a = self.act;
        let tt = (t + self.i * 1.73) * self.speed;
        let e = t - self.t0;
        let si = f32::sin;
        let mood = self.look.mood;
        let mut p = [0.0f32; N];
        p[SQ] = 1.0 + si(tt * 2.2) * 0.012;
        p[YAW] = 0.42;
        p[WL] = 0.10;
        p[WR] = 0.10;
        p[LID] = mood[0];
        p[TAIL] = si(tt * 1.1) * 0.05;
        match a {
            Pose::Work => {
                let c = tt.rem_euclid(7.0);
                p[LEAN] = 0.10;
                p[HP] = 0.20 + si(tt * 5.0) * 0.03;
                p[HR] = -0.10;
                p[WFL] = -1.05;
                p[WL] = -0.02;
                p[WFR] = -1.30 + si(tt * 11.0) * 0.16;
                p[WR] = -0.10 + si(tt * 7.0) * 0.13;
                p[EX] = si(tt * 1.8) * 0.35;
                p[EY] = -0.75;
                if c > 5.2 {
                    p[HP] = -0.14;
                    p[HR] = 0.20;
                    p[EX] = 0.5;
                    p[EY] = 0.7;
                    p[WFR] = -1.75;
                    p[WR] = 0.05;
                    p[LEAN] = 0.0;
                }
                p[Y] = si(tt * 6.5).abs() * 0.008;
            }
            Pose::Read => {
                let c = tt.rem_euclid(9.0);
                p[HP] = 0.26;
                p[HY] = si(tt * 0.9) * 0.20;
                p[EX] = si(tt * 0.9) * 0.7;
                p[EY] = -0.6;
                p[WFL] = -0.95;
                p[WFR] = -0.95;
                p[WL] = 0.15;
                p[WR] = 0.15;
                if c > 8.2 {
                    p[WFR] = -1.5;
                }
            }
            Pose::Build => {
                let h = (tt * 1.5).rem_euclid(1.0);
                let z = if h < 0.6 { smooth(0.0, 0.6, h) } else { 1.0 - smooth(0.6, 0.75, h) };
                p[WFR] = -0.6 - z * 1.9;
                p[WFL] = -0.85;
                p[WR] = 0.3;
                p[LEAN] = 0.16 - z * 0.22;
                p[HP] = 0.22 - z * 0.12;
                p[EY] = -0.5;
                p[SQ] = 1.0 + (z - 0.5) * 0.07;
                p[LID] += 0.08;
            }
            Pose::Think => {
                p[HP] = -0.20;
                p[HR] = si(tt * 0.7) * 0.22;
                p[HY] = si(tt * 0.45) * 0.45;
                p[EX] = si(tt * 0.45) * 0.7;
                p[EY] = 0.75;
                p[WFR] = -1.9;
                p[WR] = -0.28;
                p[ROLL] = si(tt * 0.7) * 0.05;
            }
            Pose::Talk => {
                p[YAW] = 0.12;
                p[JAW] = si(tt * 9.0).abs() * 0.5 + 0.05;
                p[HP] = si(tt * 4.3) * 0.08;
                p[HR] = si(tt * 2.1) * 0.10;
                p[WL] = 0.35 + si(tt * 3.1) * 0.45;
                p[WR] = 0.35 + si(tt * 2.6 + 1.0) * 0.45;
                p[WFL] = -0.4;
                p[WFR] = -0.4;
                p[Y] = si(tt * 4.3).abs() * 0.03;
            }
            Pose::Tea => {
                let c = smooth(2.5, 3.2, tt.rem_euclid(6.0)) * (1.0 - smooth(4.4, 5.0, tt.rem_euclid(6.0)));
                p[WFR] = -1.0 - c * 0.75;
                p[WR] = -0.12 * c;
                p[HP] = -0.10 * c;
                p[LID] = lerp(0.12, 0.85, c);
                p[ROLL] = si(tt * 0.9) * 0.045;
                p[HR] = si(tt * 0.9) * 0.07;
            }
            Pose::Sleep => {
                p[LID] = 1.25;
                p[SQ] = 0.95 + si(tt * 1.2) * 0.03;
                p[HP] = 0.34;
                p[HR] = 0.14;
                p[YAW] = 0.25;
            }
            Pose::Fly => {
                p[WL] = 1.25 + si(t * 24.0) * 1.0;
                p[WR] = p[WL];
                p[LEAN] = 0.55;
                p[HP] = -0.45;
                p[LID] = 0.0;
                p[TAIL] = 0.3;
                p[YAW] = 0.0;
            }
            Pose::Ask => {
                let c = tt.rem_euclid(3.4);
                p[YAW] = 0.0;
                p[LEAN] = 0.17;
                p[HP] = 0.10 + if c < 0.5 { si(c * 12.0) * 0.09 } else { 0.0 };
                p[HR] = si(tt * 1.3) * 0.13;
                p[WR] = 2.25 + si(tt * 8.0) * 0.38;
                p[WL] = 0.2;
                p[LID] = -0.12;
                p[Y] = if c > 2.6 { si((c - 2.6) * 7.8).abs() * 0.14 } else { 0.0 };
                p[SQ] = if c > 2.6 { 1.06 } else { 1.0 };
                p[JAW] = if c < 1.0 { 0.25 * si(c * 10.0).abs() } else { 0.0 };
            }
            Pose::Yay => {
                let j = clamp(e / 0.18, 0.0, 1.0);
                let u = clamp((e - 0.18) / 0.62, 0.0, 1.0);
                let d = clamp((e - 0.8) / 0.25, 0.0, 1.0);
                p[LID] = -0.1;
                if j < 1.0 {
                    p[SQ] = 0.72;
                    p[WL] = -0.1;
                    p[WR] = -0.1;
                } else if u < 1.0 {
                    p[Y] = si(u * PI) * 0.34;
                    p[SQ] = 1.16;
                    p[WL] = 2.4;
                    p[WR] = 2.4;
                    p[JAW] = 0.5;
                } else {
                    p[SQ] = lerp(0.82, 1.0, d);
                    p[WL] = 1.7 + si(t * 16.0) * 0.4;
                    p[WR] = p[WL];
                    p[JAW] = 0.4;
                    p[Y] = si(t * 8.0).abs() * 0.07;
                }
                p[YAW] = 0.15;
            }
            Pose::Sad => {
                p[LID] = 0.62;
                p[SQ] = 0.88;
                p[HP] = 0.42;
                p[LEAN] = 0.10;
                p[WL] = -0.02;
                p[WR] = -0.02;
                p[EY] = -0.7;
                p[YAW] = 0.2;
                p[HR] = si(tt * 0.8) * 0.04;
            }
        }
        // at rest a bird is never frozen: it breathes, shifts its weight,
        // and every few seconds glances off to one side and back
        if matches!(a, Pose::Tea | Pose::Read | Pose::Work | Pose::Think) {
            p[SQ] += si(tt * 1.5) * 0.018;
            let cyc = tt * 0.14;
            let g = cyc.rem_euclid(1.0);
            let k = smooth(0.55, 0.62, g) * (1.0 - smooth(0.74, 0.82, g));
            let side = if (cyc.floor() as i64).rem_euclid(2) == 0 { 1.0 } else { -1.0 };
            p[HY] += k * 0.55 * side;
            p[EX] += k * 0.85 * side;
            p[ROLL] += si(tt * 0.6) * 0.03;
        }
        if a == Pose::Sleep {
            p[SQ] += si(tt * 1.2) * 0.02;
            p[HP] += si(tt * 1.2) * 0.04;
        }
        if let Some(g) = look.filter(|_| !matches!(a, Pose::Fly | Pose::Sleep | Pose::Yay)) {
            let k = g.k;
            let yw = if a == Pose::Ask { 0.0 } else { p[YAW] };
            p[HY] = lerp(p[HY], clamp(g.x - yw, -1.05, 1.05), k);
            p[HP] = lerp(p[HP], clamp(-g.y * 0.6, -0.5, 0.45), k * 0.85);
            p[EX] = lerp(p[EX], clamp((g.x - yw) * 0.7, -1.0, 1.0), k);
            p[EY] = lerp(p[EY], clamp(g.y, -1.0, 1.0), k);
            if k > 0.6 {
                p[LID] = p[LID].min(mood[0] * 0.6);
            }
        }
        if self.poke > 0.0 {
            let q = self.poke;
            p[SQ] = 1.0 + si(q * 26.0) * 0.16 * q;
            if q > 0.35 {
                p[LID] = 0.9;
            }
            p[WL] = 0.7 + si(q * 30.0) * 0.4;
            p[WR] = p[WL];
            p[HR] = 0.25;
            p[JAW] = 0.35;
        }
        p
    }

    /// Move the springs on by `dt` seconds (in small steps, so a slow frame
    /// can't make them fly apart), or straight to the pose when `still`.
    pub fn tick(&mut self, dt: f32, t: f32, look: Option<Gaze>, still: bool) {
        let dt = dt.clamp(0.0, 0.25);
        if self.poke > 0.0 {
            self.poke -= dt;
        }
        let p = self.targets(t, look);
        if still {
            for k in 0..N {
                self.s[k] = Spring { x: p[k], v: 0.0 };
            }
        } else {
            let steps = (dt / (1.0 / 120.0)).ceil().max(1.0) as usize;
            let h = dt / steps as f32;
            for _ in 0..steps {
                for k in 0..N {
                    let (kk, dm) = (stiffness(k), damping(k));
                    let s = &mut self.s[k];
                    s.v += ((p[k] - s.x) * kk - s.v * dm) * h;
                    s.x += s.v * h;
                }
            }
        }
        self.apply(t, dt, still);
    }

    fn apply(&mut self, t: f32, dt: f32, still: bool) {
        let s = self.s;
        let a = self.act;
        let tt = t + self.i * 1.73;
        let m = &mut self.model;
        let q = s[SQ].x.max(0.2);
        let yaw = s[YAW].x + self.face;
        m.nodes[0].rot.y = yaw;
        let z = if a == Pose::Yay { s[Y].x.max(0.0) * self.leap } else { 0.0 };
        for n in [self.body, self.feet] {
            m.nodes[n].pos = v3(-yaw.sin() * z, s[Y].x, yaw.cos() * z);
        }
        m.nodes[self.body].scale = v3(1.0 / q.sqrt(), q, 1.0 / q.sqrt());
        m.nodes[self.body].rot = v3(s[LEAN].x, 0.0, s[ROLL].x);
        m.nodes[self.head].rot = v3(s[HP].x, s[HY].x, s[HR].x);
        m.nodes[self.w[0]].rot = v3(s[WFL].x, 0.0, -s[WL].x);
        m.nodes[self.w[1]].rot = v3(s[WFR].x, 0.0, s[WR].x);
        m.nodes[self.tail].rot = v3(-s[SQ].v * 0.10 + s[TAIL].x * 2.0, s[TAIL].x * 4.0 + s[YAW].v * -0.12, 0.0);
        m.nodes[self.crest].rot = v3(clamp(-s[HP].v * 0.10 - s[Y].v * 0.10, -0.6, 0.6), 0.0, clamp(-s[HR].v * 0.12 - s[HY].v * 0.06, -0.5, 0.5));
        if let Some(g) = self.tag {
            m.nodes[g].rot = v3(s[Y].v * -0.15, 0.0, (tt * 1.6).sin() * 0.08 - s[YAW].v * 0.1);
        }
        m.nodes[self.jaw].rot.x = s[JAW].x;
        let mut bl = 0.0;
        if !still || self.gentle {
            self.blink -= dt;
            if self.blink < 0.13 && self.blink > 0.0 {
                bl = 1.25;
            }
            if self.blink < 0.0 {
                self.blink = 1.6 + self.rand() * 3.4;
            }
        }
        let m = &mut self.model;
        for e in &self.eyes {
            m.nodes[e.p].rot = v3(-clamp(s[EY].x, -1.1, 1.1) * 0.34, clamp(s[EX].x, -1.1, 1.1) * 0.42, 0.0);
            let l = lid_of(s[LID].x, bl);
            m.nodes[e.l].rot = v3(-1.02 + l * 1.95, 0.0, -e.s * self.look.mood[1]);
        }
        m.nodes[self.feet].rot.x = if a == Pose::Fly { 0.8 } else { 0.0 };
        // what it holds
        let h = self.held;
        m.nodes[h.book].visible = a == Pose::Read;
        m.nodes[h.pad].visible = a == Pose::Work;
        m.nodes[h.pen].visible = a == Pose::Work;
        m.nodes[h.mug].visible = a == Pose::Tea;
        m.nodes[h.hammer].visible = a == Pose::Build;
        if a == Pose::Tea {
            let zz = clamp((-s[WFR].x - 1.0) / 0.75, 0.0, 1.0);
            m.nodes[h.mug].pos = v3(0.24 - zz * 0.14, 0.62 + zz * 0.27, 0.42 + zz * 0.05);
        }
    }

    /// Its eyes are shut in a blink right now.
    pub fn blinking(&self) -> bool {
        self.blink > 0.0 && self.blink < 0.13
    }

    /// The bird's resting height (its head's top), in bird units.
    pub fn height(&self) -> f32 {
        match self.look.kind {
            Kind::Heron => 1.62,
            Kind::Kiwi => 1.2,
            _ => 1.4,
        }
    }
}

/// How fast a kind of bird moves through its poses.
pub fn tempo(k: Kind) -> f32 {
    match k {
        Kind::Chick => 1.3,
        Kind::Kiwi => 1.15,
        Kind::Parrot | Kind::Crest => 1.08,
        Kind::Owl => 0.72,
        Kind::Heron => 0.82,
        _ => 1.0,
    }
}

/// The eyelid: the pose's lid or a blink, never further than fully shut
/// (1.25) or wider than open (-0.15), so a lid can't turn inside out.
pub fn lid_of(pose: f32, blink: f32) -> f32 {
    clamp(pose.max(blink), -0.15, 1.25)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tansy() -> Look {
        Look { kind: Kind::Parrot, c: 0x5cb52c, d: 0x37791a, b: 0xe2f59f, outfit: Outfit::Hat, mood: [0.18, 0.22] }
    }

    #[test]
    fn springs_hold_steady_at_slow_frame_rates() {
        for dt in [1.0 / 120.0, 1.0 / 30.0, 1.0 / 10.0, 0.25] {
            let mut b = Bird::new(tansy(), 3.0);
            b.set(Pose::Build, 0.0);
            let mut t = 0.0;
            for _ in 0..(20.0 / dt) as usize {
                t += dt;
                b.tick(dt, t, None, false);
                for s in &b.s {
                    assert!(s.x.is_finite() && s.x.abs() < 10.0, "dt {dt}: {s:?}");
                }
            }
        }
    }

    #[test]
    fn every_pose_settles_inside_its_limits() {
        for pose in [Pose::Work, Pose::Read, Pose::Build, Pose::Think, Pose::Talk, Pose::Tea, Pose::Sleep, Pose::Fly, Pose::Ask, Pose::Yay, Pose::Sad] {
            let mut b = Bird::new(tansy(), 1.0);
            b.set(pose, 0.0);
            let mut t = 0.0;
            for _ in 0..300 {
                t += 1.0 / 60.0;
                b.tick(1.0 / 60.0, t, None, false);
            }
            assert!(b.s[SQ].x > 0.6 && b.s[SQ].x < 1.3, "{pose:?} squash {}", b.s[SQ].x);
            assert!(b.s[HP].x.abs() < 0.8, "{pose:?} head pitch");
            assert!(b.s[Y].x > -0.1 && b.s[Y].x < 0.5, "{pose:?} hop");
        }
    }

    #[test]
    fn eyelids_never_turn_inside_out() {
        assert_eq!(lid_of(2.0, 0.0), 1.25);
        assert_eq!(lid_of(-1.0, -1.0), -0.15);
        assert_eq!(lid_of(-1.0, 0.0), 0.0);
        assert_eq!(lid_of(0.2, 1.25), 1.25);
        assert!((lid_of(0.18, 0.0) - 0.18).abs() < 1e-6);
    }

    #[test]
    fn still_means_still() {
        let mut b = Bird::new(tansy(), 2.0);
        b.set(Pose::Talk, 0.0);
        b.tick(0.016, 4.0, None, true);
        let before: Vec<f32> = b.s.iter().map(|s| s.x).collect();
        b.tick(0.016, 4.0, None, true);
        let after: Vec<f32> = b.s.iter().map(|s| s.x).collect();
        assert_eq!(before, after);
        assert!(b.s.iter().all(|s| s.v == 0.0));
    }

    #[test]
    fn every_kind_and_outfit_builds() {
        for k in Kind::ALL {
            for o in Outfit::ALL {
                let b = Bird::new(Look { kind: k, c: 0x3565d6, d: 0x1f3f97, b: 0xb9d0ff, outfit: o, mood: [0.1, 0.0] }, 0.0);
                assert!(b.model.nodes.len() > 40);
            }
        }
    }

    #[test]
    fn outfits_round_trip_by_key() {
        for o in Outfit::ALL {
            assert_eq!(Outfit::from_key(o.key()), Some(o));
        }
        assert_eq!(Outfit::from_key("tiara"), None);
    }
}
