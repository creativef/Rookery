//! The house as a real space (the mockup's world.js): rooms with depth and
//! furniture, the roof, the garden, and the light over them by day and
//! evening.

use super::gl::Light;
use super::math::{lerp, lin, shade, v3, V3};
use super::mesh;
use super::scene::{self, Mat, Model, Surface, HEMI};
use std::f32::consts::PI;

pub const RW: f32 = 3.1;
pub const RH: f32 = 2.3;
pub const RD: f32 = 2.15;
pub const HW: f32 = RW * 3.0;

/// The wallpaper colour of each kind of room, in the house's order (desk,
/// library, study, workshop, lounge, kitchen, planning room, post, studio).
pub const WALLS: [u32; 9] = [0xffc93c, 0x1fa596, 0xff8a78, 0x5aa7ec, 0x9ccc52, 0xff9d63, 0xc3a4f0, 0xf3dc93, 0xffb3cb];

/// One room of the house.
#[derive(Clone, Debug, PartialEq)]
pub struct RoomSpec {
    /// Which kind of room (0 to 8).
    pub place: usize,
    /// The rug's colour: its resident's body colour, lightened.
    pub rug: u32,
    /// Someone lives here (an empty room is dimmer and bare).
    pub lived: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct RoomAt {
    /// The room's floor centre (front-back at 0).
    pub x: f32,
    pub y: f32,
    pub place: usize,
}

pub struct House {
    pub model: Model,
    /// The house's instances, made once (it doesn't move).
    pub frame: scene::Frame,
    /// The roof windows' glass, drawn each frame with the evening's glow.
    pub attic_at: Vec<(super::math::M4, Mat)>,
    pub rooms: Vec<RoomAt>,
    pub floors: usize,
    /// The roof's round windows, lit in the evening.
    pub attic: Vec<usize>,
    /// The house's height to the roof's ridge.
    pub top: f32,
    /// Inside one room only: its furniture, piece by piece, so a piece the
    /// view would cut in half is left out.
    pub pieces: Vec<Piece>,
}

pub fn floors_for(n: usize) -> usize {
    n.div_ceil(3).max(1)
}

pub fn room_at(i: usize, floors: usize) -> RoomAt {
    let hh = RH * floors as f32;
    RoomAt { x: -HW / 2.0 + RW * ((i % 3) as f32 + 0.5), y: hh - RH * ((i / 3) as f32 + 1.0) + 0.065, place: 0 }
}

fn m(hex: u32, r: f32) -> Mat {
    Mat::of(hex, r)
}

pub fn build_house(rooms: &[RoomSpec]) -> House {
    let floors = floors_for(rooms.len());
    let hh = RH * floors as f32;
    let mut md = Model::new();
    let h = 0;
    let cream = m(0xfff3dc, 0.8);
    let wood = m(0xa8653a, 0.6);
    let wd = m(0x74401f, 0.6);
    for i in 0..=3 {
        md.cube(h, cream, -HW / 2.0 + i as f32 * RW, hh / 2.0, 0.0, 0.13, hh + 0.13, RD + 0.1);
    }
    for j in 0..=floors {
        md.cube(h, cream, 0.0, j as f32 * RH, 0.0, HW + 0.13, 0.13, RD + 0.1);
    }
    let mut at = Vec::new();
    let wall_plane = scene::plane(RW - 0.13, RH - 0.13);
    let side_plane = scene::plane(RD, RH - 0.13);
    let floor_plane = scene::plane(RW - 0.13, RD);
    let rug = scene::shape("rug", || mesh::cylinder(0.72, 0.72, 0.02, 40));
    for (i, r) in rooms.iter().enumerate() {
        let mut ra = room_at(i, floors);
        ra.place = r.place % 9;
        let g = md.group(Some(h), v3(ra.x, ra.y, 0.0));
        let wall = WALLS[ra.place];
        let dim = if r.lived { 1.0 } else { 0.8 };
        let kind = [Surface::Wall0, Surface::Wall1, Surface::Wall2][ra.place % 3];
        let bw = md.mesh(g, wall_plane, Mat::lin(lin(wall) * dim, 0.9).with(kind), v3(0.0, (RH - 0.13) / 2.0, -RD / 2.0 + 0.02));
        md.no_shadow(bw);
        let sm = Mat::lin(shade(wall, -0.06) * dim, 0.9);
        for s in [-1.0f32, 1.0] {
            let w = md.mesh(g, side_plane, sm, v3(s * (RW / 2.0 - 0.068), (RH - 0.13) / 2.0, 0.0));
            md.ry(w, -s * PI / 2.0);
            md.no_shadow(w);
        }
        let f = md.mesh(g, floor_plane, Mat::of(0xffffff, 0.5).with(Surface::Floor), v3(0.0, 0.004, 0.0));
        md.rx(f, -PI / 2.0);
        md.no_shadow(f);
        if r.lived {
            let rg = md.mesh(g, rug, Mat::lin(shade(r.rug, 0.35), 1.0), v3(-0.42, 0.012, 0.42));
            md.no_shadow(rg);
        }
        furnish(&mut md, g, ra.place, wood, wd, cream);
        at.push(ra);
    }
    // the roof
    let roof = scene::shape(&format!("roof:{floors}"), || mesh::extrude(&[(-HW / 2.0 - 0.55, 0.0), (HW / 2.0 + 0.55, 0.0), (HW / 2.0 - 1.5, 1.75), (-HW / 2.0 + 1.5, 1.75)], RD + 0.5));
    md.mesh(h, roof, m(0xe0402f, 0.65), v3(0.0, hh + 0.08, -RD / 2.0 - 0.25));
    let (tl, tl2) = (m(0xc7311f, 0.65), m(0xee5a42, 0.65));
    for r in 0..6 {
        let y = 0.16 + r as f32 * 0.27;
        let half = HW / 2.0 + 0.42 - y * 1.17;
        let mut x = -half;
        while x < half {
            let k = ((x * 9.0).round() as i32 + r) % 3;
            let t = md.ball(h, if k != 0 { tl } else { tl2 }, x + (r % 2) as f32 * 0.17, hh + 0.08 + y, RD / 2.0 + 0.33, 0.165, 0.15, 0.05);
            md.no_shadow(t);
            x += 0.34;
        }
    }
    let mut attic = Vec::new();
    for x in [-1.7f32, 1.1] {
        let w = md.tube(h, cream, x, hh + 1.0, RD / 2.0 + 0.36, 0.42, 0.14);
        md.rx(w, 1.57);
        let q = md.tube(h, m(0x8fd6f0, 0.1), x, hh + 1.0, RD / 2.0 + 0.42, 0.32, 0.08);
        md.rx(q, 1.57);
        md.nodes[q].visible = false;
        attic.push(q);
        md.cube(h, cream, x, hh + 1.0, RD / 2.0 + 0.47, 0.05, 0.62, 0.03);
        md.cube(h, cream, x, hh + 1.0, RD / 2.0 + 0.47, 0.62, 0.05, 0.03);
    }
    md.cube(h, m(0xb85a34, 0.8), 2.9, hh + 1.85, -0.2, 0.55, 1.1, 0.55);
    md.cube(h, m(0x8f4020, 0.8), 2.9, hh + 2.42, -0.2, 0.72, 0.16, 0.72);
    // the ground and the garden
    let ground = scene::shape("ground", || mesh::cylinder(9.0, 9.6, 0.5, 64));
    let gr = md.mesh(h, ground, m(0x5fae4f, 1.0), v3(0.0, -0.32, 0.0));
    md.nodes[gr].scale = v3(1.0, 1.0, 0.55);
    for i in 0..14 {
        let s = if i % 2 == 1 { 1.0 } else { -1.0 };
        let x = s * (HW / 2.0 + 0.5 + (i % 7) as f32 * 0.36);
        let z = 0.4 + ((i * 37) % 10) as f32 / 6.0;
        let k = (i % 3) as f32;
        md.ball(h, m([0x3d9445, 0x56ad49, 0x2f7d42][i % 3], 1.0), x, 0.02 + 0.1 * k, z, 0.34, 0.32 + 0.1 * k, 0.3);
        md.ball(h, m([0xff6f61, 0xffd447, 0xffffff][i % 3], 0.62), x + 0.08, 0.42 + 0.12 * k, z + 0.2, 0.07, 0.07, 0.07);
    }
    let mut frame = scene::Frame::default();
    frame.add(&md, &super::math::M4::IDENTITY);
    let world = md.world(&super::math::M4::IDENTITY);
    let attic_at = attic.iter().map(|q| (world[*q].0, md.nodes[*q].mat)).collect();
    House { model: md, frame, attic_at, rooms: at, floors, attic, top: hh + 1.83, pieces: Vec::new() }
}

/// How far the inside of one room reaches toward the viewer, and up and
/// out: far enough that no view of it ever finds an edge.
const REACH: f32 = 18.0;

/// One room alone, as its resident sees it: its walls, floor and ceiling
/// run on past the view, with no other room, roof or garden.
pub fn build_inside(r: &RoomSpec) -> House {
    let mut md = Model::new();
    let h = 0;
    let cream = m(0xfff3dc, 0.8);
    let wood = m(0xa8653a, 0.6);
    let wd = m(0x74401f, 0.6);
    let mut ra = room_at(0, 1);
    ra.x = 0.0;
    ra.place = r.place % 9;
    let g = md.group(Some(h), v3(ra.x, ra.y, 0.0));
    let wall = WALLS[ra.place];
    let kind = [Surface::Wall0, Surface::Wall1, Surface::Wall2][ra.place % 3];
    let top = RH - 0.13;
    let back = scene::plane(RW - 0.13, top);
    let bw = md.mesh(g, back, Mat::lin(lin(wall), 0.9).with(kind), v3(0.0, top / 2.0, -RD / 2.0 + 0.02));
    md.no_shadow(bw);
    // the side walls, floor and ceiling run on toward the viewer
    let deep = RD + REACH;
    let zc = -RD / 2.0 + deep / 2.0;
    let side = scene::plane(deep, top);
    let sm = Mat::lin(shade(wall, -0.06), 0.9);
    for s in [-1.0f32, 1.0] {
        let w = md.mesh(g, side, sm, v3(s * (RW / 2.0 - 0.068), top / 2.0, zc));
        md.ry(w, -s * PI / 2.0);
        md.no_shadow(w);
    }
    let floor = scene::plane(RW - 0.13, deep);
    let f = md.mesh(g, floor, Mat::of(0xffffff, 0.5).with(Surface::Floor), v3(0.0, 0.004, zc));
    md.rx(f, -PI / 2.0);
    md.no_shadow(f);
    let c = md.mesh(g, floor, cream, v3(0.0, top, zc));
    md.rx(c, PI / 2.0);
    md.no_shadow(c);
    // the skirting where floor meets wall, so the corner reads
    md.cube(g, shade_mat(wall, -0.25), 0.0, 0.05, -RD / 2.0 + 0.04, RW - 0.13, 0.1, 0.03);
    if r.lived {
        let rug = scene::shape("rug", || mesh::cylinder(0.72, 0.72, 0.02, 40));
        let rg = md.mesh(g, rug, Mat::lin(shade(r.rug, 0.35), 1.0), v3(-0.42, 0.012, 0.42));
        md.no_shadow(rg);
    }
    let from = md.nodes.len();
    let _ = HEMI;
    furnish(&mut md, g, ra.place, wood, wd, cream);
    let pieces = pieces_of(&md, from);
    let mut frame = scene::Frame::default();
    frame.add(&md, &super::math::M4::IDENTITY);
    House { model: md, frame, attic_at: Vec::new(), rooms: vec![ra], floors: 1, attic: Vec::new(), top: RH, pieces }
}

fn shade_mat(hex: u32, k: f32) -> Mat {
    Mat::lin(shade(hex, k), 0.8)
}

/// The furniture from node `from` on, grouped into pieces (parts that touch
/// are one piece: a table and its legs), each with its left and right edge.
pub fn pieces_of(md: &Model, from: usize) -> Vec<Piece> {
    let world = md.world(&super::math::M4::IDENTITY);
    // each part's box in the world: its centre and half size on each axis
    let boxes: Vec<(usize, V3, V3)> = (from..md.nodes.len())
        .filter(|i| md.nodes[*i].geo.is_some())
        .map(|i| {
            let w = &world[i].0 .0;
            let e = match md.nodes[i].geo {
                Some(scene::BOX) => v3(0.5, 0.5, 0.5),
                Some(scene::TUBE) | Some(scene::CONE) => v3(1.0, 0.5, 1.0),
                _ => v3(1.0, 1.0, 1.0),
            };
            // columns of the world matrix scale the unit shape's axes
            let half = v3(
                w[0].abs() * e.x + w[4].abs() * e.y + w[8].abs() * e.z,
                w[1].abs() * e.x + w[5].abs() * e.y + w[9].abs() * e.z,
                w[2].abs() * e.x + w[6].abs() * e.y + w[10].abs() * e.z,
            );
            (i, v3(w[12], w[13], w[14]), half)
        })
        .collect();
    let n = boxes.len();
    let mut up: Vec<usize> = (0..n).collect();
    fn root(up: &mut Vec<usize>, mut i: usize) -> usize {
        while up[i] != i {
            up[i] = up[up[i]];
            i = up[i];
        }
        i
    }
    let gap = 0.03;
    for a in 0..n {
        for b in a + 1..n {
            let (_, pa, ha) = boxes[a];
            let (_, pb, hb) = boxes[b];
            let touch = (pa.x - pb.x).abs() <= ha.x + hb.x + gap && (pa.y - pb.y).abs() <= ha.y + hb.y + gap && (pa.z - pb.z).abs() <= ha.z + hb.z + gap;
            if touch {
                let (ra, rb) = (root(&mut up, a), root(&mut up, b));
                up[ra] = rb;
            }
        }
    }
    let mut out: Vec<(usize, Piece)> = Vec::new();
    for k in 0..n {
        let r = root(&mut up, k);
        let (i, p, hh) = boxes[k];
        match out.iter_mut().find(|o| o.0 == r) {
            Some((_, o)) => {
                o.nodes.push(i);
                o.left = o.left.min(p.x - hh.x);
                o.right = o.right.max(p.x + hh.x);
                o.front = o.front.max(p.z + hh.z);
                o.lo = v3(o.lo.x.min(p.x - hh.x), o.lo.y.min(p.y - hh.y), o.lo.z.min(p.z - hh.z));
                o.hi = v3(o.hi.x.max(p.x + hh.x), o.hi.y.max(p.y + hh.y), o.hi.z.max(p.z + hh.z));
            }
            None => out.push((r, Piece { nodes: vec![i], left: p.x - hh.x, right: p.x + hh.x, front: p.z + hh.z, lo: p - hh, hi: p + hh })),
        }
    }
    out.into_iter().map(|(_, p)| p).collect()
}

/// One piece of furniture: its parts, and its edges in the room.
#[derive(Clone, Debug)]
pub struct Piece {
    pub nodes: Vec<usize>,
    pub left: f32,
    pub right: f32,
    /// Its nearest point to the viewer (the narrowest part of the view it must fit).
    pub front: f32,
    /// Its box in the room.
    pub lo: V3,
    pub hi: V3,
}

fn table(md: &mut Model, g: usize, wood: Mat, wd: Mat, x: f32, w: f32, y: f32, z: f32, d: f32) {
    md.cube(g, wood, x, y, z, w, 0.07, d);
    for a in [-1.0f32, 1.0] {
        for b in [-1.0f32, 1.0] {
            md.tube(g, wd, x + a * (w / 2.0 - 0.07), y / 2.0, z + b * (d / 2.0 - 0.07), 0.03, y);
        }
    }
}

fn window(md: &mut Model, g: usize, cream: Mat, x: f32, y: f32) {
    md.cube(g, cream, x, y, -1.03, 0.78, 0.86, 0.07);
    let q = md.cube(g, m(0xa8e4ff, 0.1).glow(0x8fd8ff, 0.35), x, y, -1.0, 0.64, 0.72, 0.05);
    md.no_shadow(q);
    md.cube(g, cream, x, y, -0.97, 0.04, 0.72, 0.03);
    md.cube(g, cream, x, y, -0.97, 0.64, 0.04, 0.03);
}

fn lamp(md: &mut Model, g: usize, wd: Mat, x: f32) {
    md.tube(g, wd, x, 2.0, 0.0, 0.012, 0.42);
    md.cone(g, m(0xffdf70, 0.55), x, 1.75, 0.0, 0.22, 0.24);
    md.ball(g, m(0xfff6d8, 0.62).glow(0xffe19a, 1.4), x, 1.64, 0.0, 0.07, 0.07, 0.07);
}

const PC: [u32; 7] = [0xe8392c, 0xffcf33, 0xfff3dc, 0x1d5b74, 0x7cbf45, 0xe0527f, 0x5aa7ec];

/// Each kind of room's furniture, as the mockup's `furnish`.
pub fn furnish(md: &mut Model, g: usize, place: usize, wood: Mat, wd: Mat, cream: Mat) {
    let c = |hex: u32| m(hex, 0.55);
    match place {
        0 => {
            window(md, g, cream, 0.5, 1.35);
            table(md, g, wood, wd, 0.72, 1.05, 0.62, -0.12, 0.62);
            let s = md.cube(g, c(0x232a44), 0.75, 0.83, -0.18, 0.50, 0.34, 0.04);
            md.rx(s, -0.18);
            let s = md.cube(g, m(0xffffff, 0.62).glow(0xffffff, 0.35), 0.75, 0.835, -0.15, 0.44, 0.28, 0.03);
            md.rx(s, -0.18);
            md.cube(g, c(0x39415f), 0.75, 0.67, 0.05, 0.50, 0.03, 0.22);
            lamp(md, g, wd, 1.05);
        }
        1 => {
            for (o, x) in [0.35f32, 1.13].into_iter().enumerate() {
                md.cube(g, wd, x, 1.0, -0.88, 0.74, 2.0, 0.30);
                for r in 0..4 {
                    md.cube(g, wood, x, 0.30 + r as f32 * 0.47, -0.78, 0.68, 0.04, 0.34);
                    for b in 0..6 {
                        let hgt = 0.24 + ((b * 7 + r * 5 + o) % 4) as f32 * 0.035;
                        md.cube(g, c(PC[(b * 3 + r * 2 + o) % 7]), x - 0.27 + b as f32 * 0.105, 0.32 + r as f32 * 0.47 + hgt / 2.0, -0.70, 0.085, hgt, 0.22);
                    }
                }
            }
            md.cube(g, c(0xe8392c), 0.9, 0.06, 0.35, 0.40, 0.1, 0.3);
            md.cube(g, c(0xffcf33), 0.92, 0.15, 0.35, 0.36, 0.08, 0.27);
        }
        2 => {
            window(md, g, cream, 0.35, 1.35);
            table(md, g, wood, wd, 0.78, 1.05, 0.62, -0.12, 0.62);
            for q in 0..7 {
                md.cube(g, c(if q % 2 == 1 { 0xffffff } else { 0xefe8da }), 0.62 + (q % 3) as f32 * 0.012, 0.67 + q as f32 * 0.035, -0.1, 0.34, 0.03, 0.26);
            }
            md.tube(g, c(0xe0527f), 1.08, 0.76, -0.12, 0.075, 0.2);
            for r in [-0.3f32, 0.0, 0.3] {
                let l = md.ball(g, c(0x3d9445), 1.08 + r * 0.2, 0.98, -0.12, 0.05, 0.17, 0.03);
                md.rz(l, -r * 1.6);
            }
            lamp(md, g, wd, 0.8);
        }
        3 => {
            md.cube(g, wood, 0.62, 1.42, -1.0, 1.5, 0.8, 0.06);
            md.cube(g, c(0xe8392c), 0.15, 1.52, -0.93, 0.17, 0.12, 0.09);
            md.tube(g, cream, 0.15, 1.32, -0.93, 0.022, 0.34);
            md.mesh(g, scene::torus(0.17, 0.05, 10, 28, PI * 2.0), c(0xffcf33), v3(0.65, 1.44, -0.92));
            for q in 0..8 {
                let a = q as f32 * 0.785;
                let b = md.cube(g, c(0xffcf33), 0.65 + a.cos() * 0.22, 1.44 + a.sin() * 0.22, -0.92, 0.07, 0.07, 0.07);
                md.rz(b, a);
            }
            md.tube(g, c(0x5aa7ec), 1.12, 1.42, -0.93, 0.03, 0.42);
            table(md, g, wood, wd, 0.72, 1.15, 0.62, -0.12, 0.62);
            md.cube(g, c(0xff8a3d), 0.72, 0.78, -0.15, 0.44, 0.25, 0.3);
            md.cube(g, c(0xfff3dc), 0.72, 0.94, -0.15, 0.3, 0.07, 0.2);
        }
        4 => {
            window(md, g, cream, -0.65, 1.35);
            md.ball(g, c(0xff6f4f), 0.82, 0.30, -0.30, 0.52, 0.28, 0.42);
            md.ball(g, c(0xff7d5e), 0.82, 0.70, -0.62, 0.50, 0.50, 0.18);
            for s in [-1.0f32, 1.0] {
                md.ball(g, c(0xee5538), 0.82 + s * 0.46, 0.45, -0.25, 0.13, 0.24, 0.36);
            }
            md.tube(g, wd, 1.33, 0.85, -0.75, 0.02, 1.6);
            md.cone(g, c(0xffdf70), 1.33, 1.68, -0.75, 0.23, 0.26);
        }
        5 => {
            md.cube(g, c(0x1f8f8a), 0.72, 0.38, -0.68, 1.35, 0.76, 0.62);
            md.cube(g, cream, 0.72, 0.79, -0.66, 1.42, 0.07, 0.7);
            for x in [0.38f32, 1.05] {
                md.cube(g, c(0x187571), x, 0.40, -0.36, 0.52, 0.56, 0.03);
                md.ball(g, c(0xffcf33), x + 0.16, 0.42, -0.33, 0.03, 0.03, 0.03);
            }
            md.ball(g, c(0xe8392c), 0.95, 0.96, -0.62, 0.17, 0.14, 0.17);
            md.ball(g, c(0x232a44), 0.95, 1.11, -0.62, 0.035, 0.03, 0.035);
            md.mesh(g, scene::torus(0.13, 0.02, 8, 20, 3.14), c(0x232a44), v3(0.95, 1.03, -0.62));
            md.cube(g, wood, 0.7, 1.55, -0.9, 1.3, 0.05, 0.26);
            for (q, x) in [0.2f32, 0.5, 0.8, 1.1].into_iter().enumerate() {
                md.tube(g, c(PC[q]), x, 1.67, -0.9, 0.085, 0.2);
            }
        }
        6 => {
            md.cube(g, c(0xffffff), 0.55, 1.32, -1.0, 1.45, 1.05, 0.06);
            for r in 0..4 {
                for q in 0..6 {
                    let col = if (r * 5 + q * 3) % 4 == 0 { PC[(r + q) % 7] } else { 0xeee6fb };
                    md.cube(g, c(col), q as f32 * 0.22, 1.66 - r as f32 * 0.22, -0.95, 0.18, 0.17, 0.03);
                }
            }
            table(md, g, wood, wd, 0.85, 0.8, 0.5, -0.12, 0.62);
        }
        7 => {
            md.cube(g, wd, 0.6, 1.28, -0.9, 1.42, 1.2, 0.30);
            for r in 0..4 {
                for q in 0..5 {
                    md.cube(g, c(0xd59a62), 0.06 + q as f32 * 0.27, 1.70 - r as f32 * 0.28, -0.77, 0.235, 0.23, 0.08);
                    if (r * 3 + q) % 4 != 0 {
                        md.cube(g, c([0xffffff, 0xffd9c7, 0xcfeaff][(r + q) % 3]), 0.06 + q as f32 * 0.27, 1.66 - r as f32 * 0.28, -0.71, 0.17, 0.13, 0.06);
                    }
                }
            }
            table(md, g, wood, wd, 0.85, 0.95, 0.5, 0.05, 0.62);
            md.cube(g, c(0xffffff), 0.75, 0.56, 0.05, 0.3, 0.05, 0.2);
        }
        _ => {
            window(md, g, cream, -0.72, 1.35);
            for (q, x) in [0.45f32, 1.15].into_iter().enumerate() {
                let l = md.tube(g, wd, x, 0.85, -0.45, 0.028, 1.75);
                md.rz(l, if q == 1 { 0.13 } else { -0.13 });
            }
            let cv = md.cube(g, m(0xffffff, 0.62).with(Surface::Painting), 0.80, 1.15, -0.38, 0.92, 0.86, 0.05);
            md.rx(cv, -0.1);
            md.cube(g, wood, 0.80, 0.69, -0.33, 1.0, 0.05, 0.14);
            md.tube(g, c(0x5aa7ec), 1.28, 0.12, 0.3, 0.10, 0.22);
            for q in [-1.0f32, 0.0, 1.0] {
                let b = md.tube(g, wood, 1.28 + q * 0.04, 0.33, 0.3, 0.012, 0.3);
                md.rz(b, -q * 0.2);
            }
        }
    }
    let _ = HEMI;
}

/// The mockup's lights, from day (`eve` 0) to evening (1). `lamps` are the
/// rooms whose lamp is on in the evening.
pub fn light(eve: f32, lamps: &[V3], shadow_to: V3, shadow_half: f32) -> Light {
    let hemi_i = lerp(2.9, 0.95, eve);
    let sky = lin(0xffffff).lerp(lin(0x7f8fe0), eve) * hemi_i;
    let ground = lin(0xffd9b8) * hemi_i;
    let sun_i = lerp(2.6, 0.4, eve);
    let back_i = lerp(1.2, 1.6, eve);
    let sun_from = v3(-7.0, 13.0, 13.0);
    let sun_to = v3(0.0, 3.0, 0.0);
    let dir = sun_from - sun_to;
    let points = if eve > 0.01 { lamps.iter().map(|p| (*p, lin(0xffc26b) * (7.5 * eve))).collect() } else { Vec::new() };
    let hb = shadow_half;
    Light {
        sky,
        ground,
        sun_dir: dir.norm(),
        sun: lin(0xfff0cf) * sun_i,
        back_dir: v3(6.0, 5.0, -8.0).norm(),
        back: lin(0x8fd0ff) * back_i,
        points,
        exposure: 0.80,
        shadow_from: shadow_to + dir.norm() * 20.0,
        shadow_to,
        shadow_box: [-hb, hb, -hb, hb, 1.0, 45.0],
    }
}
