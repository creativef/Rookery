//! A project's house: six rooms on two floors with a strip under each for
//! its name and what's going on there, a bare wooden roof that gets its
//! tiles as things are proven, ladders while the work goes on, and a flag
//! when it's finished. One house for a project's page, up to three in a
//! row for the street.

use super::math::{lin, shade, v3};
use super::mesh;
use super::scene::{self, Mat, Model, Surface};
use super::world::{furnish, House, RoomAt, RoomSpec, HW, RD, RH, RW, WALLS};
use std::f32::consts::PI;

/// The strip under each floor's rooms, for the name and the line under it.
pub const BAND: f32 = 0.78;
const PITCH: f32 = RH + BAND;
/// Where the roof starts.
pub const TOP: f32 = PITCH * 2.0;
pub const ROOMS: usize = 6;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Site {
    /// Who lives where; None is an empty room, still bare wood.
    pub rooms: [Option<RoomSpec>; ROOMS],
    /// How much of the roof is on: proven, out of so many.
    pub proven: usize,
    pub of: usize,
    /// Finished: a flag, and no ladders.
    pub done: bool,
}

/// Where a room's floor centre is, in a house standing at `x0`.
pub fn room_at(x0: f32, i: usize) -> RoomAt {
    RoomAt { x: x0 - HW / 2.0 + RW * ((i % 3) as f32 + 0.5), y: TOP - PITCH * ((i / 3) as f32 + 1.0) + BAND + 0.01, place: 0 }
}

/// Where house `k` of `n` stands, `gap` apart.
pub fn stand(k: usize, n: usize, gap: f32) -> f32 {
    (k as f32 - (n as f32 - 1.0) / 2.0) * gap
}

fn roof_spots() -> Vec<(f32, f32, usize)> {
    let mut v = Vec::new();
    for r in 0..6 {
        let y = 0.18 + r as f32 * 0.28;
        let half = HW / 2.0 + 0.44 - y * 1.17;
        let mut x = -half;
        while x < half {
            v.push((x + (r % 2) as f32 * 0.17, y, r));
            x += 0.34;
        }
    }
    v
}

pub fn build(sites: &[Site], gap: f32, snow: bool) -> House {
    let mut md = Model::new();
    let h = 0;
    let m = |hex: u32, r: f32| Mat::of(hex, r);
    let cream = m(0xfff3dc, 0.8);
    let wood = m(0xa8653a, 0.6);
    let wd = m(0x74401f, 0.6);
    let pole = m(0xc9a06a, 0.8);
    let mut at = Vec::new();
    let spots = roof_spots();
    let (wall_plane, side_plane, floor_plane) = (scene::plane(RW - 0.13, RH - 0.07), scene::plane(RD, RH - 0.07), scene::plane(RW - 0.13, RD));
    let rug = scene::shape("rug", || mesh::cylinder(0.72, 0.72, 0.02, 40));
    let roof = scene::shape("site-roof", || mesh::extrude(&[(-HW / 2.0 - 0.55, 0.0), (HW / 2.0 + 0.55, 0.0), (HW / 2.0 - 1.5, 1.75), (-HW / 2.0 + 1.5, 1.75)], RD + 0.4));
    let ground = if snow { 0xf3f7fb } else { 0x6fb85c };
    let g = md.cube(h, m(ground, 1.0), 0.0, -0.25, 14.0, 160.0, 0.5, 40.0);
    let _ = g;
    for (k, s) in sites.iter().enumerate() {
        let x0 = stand(k, sites.len(), gap);
        for i in 0..=3 {
            md.cube(h, cream, x0 - HW / 2.0 + i as f32 * RW, TOP / 2.0, 0.0, 0.13, TOP, RD + 0.1);
        }
        for r in 0..2 {
            md.cube(h, cream, x0, r as f32 * PITCH + BAND / 2.0, 0.0, HW + 0.13, BAND, RD + 0.14);
        }
        md.cube(h, cream, x0, TOP, 0.0, HW + 0.13, 0.13, RD + 0.1);
        for (i, r) in s.rooms.iter().enumerate() {
            let mut ra = room_at(x0, i);
            let g = md.group(Some(h), v3(ra.x, ra.y, 0.0));
            let (back, side, floor) = match r {
                Some(r) => {
                    ra.place = r.place % 9;
                    let wall = WALLS[ra.place];
                    let kind = [Surface::Wall0, Surface::Wall1, Surface::Wall2][ra.place % 3];
                    (Mat::lin(lin(wall), 0.9).with(kind), Mat::lin(shade(wall, -0.06), 0.9), Mat::of(0xffffff, 0.5).with(Surface::Floor))
                }
                None => (m(0xcfc3ad, 1.0), m(0xc4b79f, 1.0), m(0xb9a888, 1.0)),
            };
            let bw = md.mesh(g, wall_plane, back, v3(0.0, (RH - 0.07) / 2.0, -RD / 2.0 + 0.02));
            md.no_shadow(bw);
            for s in [-1.0f32, 1.0] {
                let w = md.mesh(g, side_plane, side, v3(s * (RW / 2.0 - 0.068), (RH - 0.07) / 2.0, 0.0));
                md.ry(w, -s * PI / 2.0);
                md.no_shadow(w);
            }
            let f = md.mesh(g, floor_plane, floor, v3(0.0, 0.01, 0.0));
            md.rx(f, -PI / 2.0);
            md.no_shadow(f);
            match r {
                Some(r) => {
                    let rg = md.mesh(g, rug, Mat::lin(shade(r.rug, 0.35), 1.0), v3(-0.42, 0.02, 0.42));
                    md.no_shadow(rg);
                    furnish(&mut md, g, ra.place, wood, wd, cream);
                }
                None => {
                    for q in -2..=2 {
                        md.cube(g, pole, q as f32 * 0.6, RH / 2.0 - 0.04, -RD / 2.0 + 0.08, 0.09, RH - 0.1, 0.1);
                    }
                    md.cube(g, pole, 0.0, 1.15, -RD / 2.0 + 0.08, RW - 0.2, 0.09, 0.1);
                    md.cube(g, pole, 0.55, 0.09, 0.1, 1.1, 0.09, 0.2);
                    md.cube(g, pole, 0.6, 0.18, 0.05, 1.1, 0.09, 0.2);
                }
            }
            at.push(ra);
        }
        // the roof: bare wood, and the tiles that are on
        md.mesh(h, roof, m(if s.done { 0xc7311f } else { 0xe6c594 }, 0.95), v3(x0, TOP + 0.07, -RD / 2.0 - 0.2));
        if !s.done {
            let mut x = -4.2f32;
            while x <= 4.3 {
                let c = md.cube(h, pole, x0 + x * 0.86, TOP + 0.07 + 0.875, RD / 2.0 + 0.23, 0.1, 1.75, 0.06);
                md.rz(c, x * 0.085);
                x += 0.84;
            }
        }
        md.cube(h, wood, x0, TOP + 0.1, RD / 2.0 + 0.25, HW + 1.1, 0.12, 0.1);
        md.cube(h, wood, x0, TOP + 1.77, RD / 2.0 + 0.22, HW - 2.9, 0.12, 0.1);
        let on = if s.done { spots.len() } else { tiles_on(s.proven, s.of) };
        for (x, y, r) in spots.iter().take(on) {
            let k = ((x * 9.0).round() as i32 + *r as i32).rem_euclid(3);
            let t = md.ball(h, m(if k != 0 { 0xc7311f } else { 0xee5a42 }, 0.6), x0 + x, TOP + 0.08 + y, RD / 2.0 + 0.33, 0.175, 0.165, 0.06);
            md.no_shadow(t);
        }
        md.cube(h, m(0xb85a34, 0.8), x0 + 2.6, TOP + 1.95, -0.2, 0.55, 1.0, 0.55);
        md.cube(h, m(0x8f4020, 0.8), x0 + 2.6, TOP + 2.48, -0.2, 0.72, 0.16, 0.72);
        if s.done {
            md.tube(h, wd, x0 - 1.6, TOP + 2.3, 0.0, 0.035, 1.5);
            md.cube(h, m(0xffcf33, 0.7), x0 - 1.1, TOP + 2.75, 0.0, 0.95, 0.55, 0.03);
        } else {
            for s in [-1.0f32, 1.0] {
                let x = x0 + s * (HW / 2.0 + 0.62);
                for d in [0.0f32, 0.55] {
                    md.tube(h, pole, x + s * d, TOP / 2.0 + 0.5, 0.9, 0.045, TOP + 1.2);
                }
                for q in 0..7 {
                    md.cube(h, pole, x + s * 0.27, 0.5 + q as f32, 0.9, 0.62, 0.06, 0.06);
                }
            }
        }
        if snow {
            md.cube(h, m(0xf6f9ff, 0.9), x0, TOP + 1.86, 0.0, HW - 2.7, 0.12, RD + 0.5);
        }
        for i in 0..8 {
            let s = if i % 2 == 1 { 1.0f32 } else { -1.0 };
            let q = x0 + s * (HW / 2.0 + 0.35 + (i % 4) as f32 * 0.2);
            let z = 1.5 + (i % 3) as f32 * 0.3;
            md.ball(h, m([0x3d9445, 0x56ad49, 0x2f7d42][i % 3], 1.0), q, 0.15, z, 0.32, 0.32, 0.3);
            if snow {
                md.ball(h, m(0xffffff, 1.0), q, 0.38, z, 0.22, 0.12, 0.2);
            }
        }
    }
    let mut frame = scene::Frame::default();
    frame.add(&md, &super::math::M4::IDENTITY);
    House { model: md, frame, attic_at: Vec::new(), rooms: at, floors: 2, attic: Vec::new(), top: TOP + 1.83, pieces: Vec::new() }
}

/// How many tiles are on the roof. Always a few less than all until the
/// last thing is proven.
pub fn tiles_on(proven: usize, of: usize) -> usize {
    let all = roof_spots().len();
    if of == 0 || proven == 0 {
        0
    } else if proven >= of {
        all
    } else {
        (all * proven / of).min(all - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_roof_fills_with_what_is_proven_and_only_a_finished_house_flies_a_flag() {
        let all = roof_spots().len();
        assert_eq!((tiles_on(0, 12), tiles_on(12, 12), tiles_on(0, 0)), (0, all, 0));
        assert!((1..12).all(|n| tiles_on(n, 12) < tiles_on(n + 1, 12)));
        let mut s = Site { of: 12, ..Default::default() };
        let bare = build(std::slice::from_ref(&s), 13.0, false).frame.count();
        s.proven = 6;
        let half = build(std::slice::from_ref(&s), 13.0, false).frame.count();
        assert_eq!(half - bare, tiles_on(6, 12));
        assert_eq!(build(&[s.clone(), s], 13.0, true).rooms.len(), 12);
    }
}
