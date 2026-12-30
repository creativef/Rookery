//! Shapes, built the way three.js builds them (same vertex order, normals,
//! uvs and winding), so the mockup's parts come out the same size and way up.

use super::math::{v3, V3};
use std::f32::consts::PI;

#[derive(Clone, Debug, Default)]
pub struct Geo {
    pub pos: Vec<[f32; 3]>,
    pub nor: Vec<[f32; 3]>,
    pub uv: Vec<[f32; 2]>,
    /// Vertex colours (linear); white when the shape has none.
    pub col: Vec<[f32; 3]>,
    pub idx: Vec<u32>,
}

impl Geo {
    fn push(&mut self, p: V3, n: V3, uv: [f32; 2]) -> u32 {
        self.pos.push(p.arr());
        self.nor.push(n.arr());
        self.uv.push(uv);
        self.col.push([1.0, 1.0, 1.0]);
        (self.pos.len() - 1) as u32
    }
    fn tri(&mut self, a: u32, b: u32, c: u32) {
        self.idx.extend_from_slice(&[a, b, c]);
    }

    /// Smooth normals from the faces, as computeVertexNormals.
    pub fn compute_normals(&mut self) {
        let mut acc = vec![V3::default(); self.pos.len()];
        let p = |i: u32| {
            let q = self.pos[i as usize];
            v3(q[0], q[1], q[2])
        };
        for t in self.idx.chunks(3) {
            let (a, b, c) = (t[0], t[1], t[2]);
            let n = (p(c) - p(b)).cross(p(a) - p(b));
            for i in [a, b, c] {
                acc[i as usize] = acc[i as usize] + n;
            }
        }
        self.nor = acc.into_iter().map(|n| n.norm().arr()).collect();
    }
}

/// SphereGeometry(radius, widthSegments, heightSegments, phiStart, phiLength,
/// thetaStart, thetaLength).
pub fn sphere(r: f32, ws: u32, hs: u32, phi0: f32, phil: f32, th0: f32, thl: f32) -> Geo {
    let mut g = Geo::default();
    let th_end = (th0 + thl).min(PI);
    let mut grid = Vec::new();
    for iy in 0..=hs {
        let v = iy as f32 / hs as f32;
        let mut row = Vec::new();
        let mut u_off = 0.0;
        if iy == 0 && th0 == 0.0 {
            u_off = 0.5 / ws as f32;
        } else if iy == hs && th_end == PI {
            u_off = -0.5 / ws as f32;
        }
        for ix in 0..=ws {
            let u = ix as f32 / ws as f32;
            let (sp, cp) = (phi0 + u * phil).sin_cos();
            let (st, ct) = (th0 + v * thl).sin_cos();
            let p = v3(-r * cp * st, r * ct, r * sp * st);
            row.push(g.push(p, p.norm(), [u + u_off, 1.0 - v]));
        }
        grid.push(row);
    }
    for iy in 0..hs as usize {
        for ix in 0..ws as usize {
            let a = grid[iy][ix + 1];
            let b = grid[iy][ix];
            let c = grid[iy + 1][ix];
            let d = grid[iy + 1][ix + 1];
            if iy != 0 || th0 > 0.0 {
                g.tri(a, b, d);
            }
            if iy != hs as usize - 1 || th_end < PI {
                g.tri(b, c, d);
            }
        }
    }
    g
}

/// CylinderGeometry(radiusTop, radiusBottom, height, radialSegments, 1,
/// openEnded false, 0, 2π, arc ...). A cone has radiusTop 0.
pub fn cylinder(rt: f32, rb: f32, h: f32, radial: u32) -> Geo {
    let mut g = Geo::default();
    let hh = h / 2.0;
    let slope = (rb - rt) / h;
    let mut rows = Vec::new();
    for y in 0..=1u32 {
        let v = y as f32;
        let radius = v * (rb - rt) + rt;
        let mut row = Vec::new();
        for x in 0..=radial {
            let u = x as f32 / radial as f32;
            let th = u * 2.0 * PI;
            let (s, c) = th.sin_cos();
            let p = v3(radius * s, -v * h + hh, radius * c);
            row.push(g.push(p, v3(s, slope, c).norm(), [u, 1.0 - v]));
        }
        rows.push(row);
    }
    for x in 0..radial as usize {
        let a = rows[0][x];
        let b = rows[1][x];
        let c = rows[1][x + 1];
        let d = rows[0][x + 1];
        // three.js drops the degenerate triangle at a pointed end
        if rt > 0.0 {
            g.tri(a, b, d);
        }
        if rb > 0.0 {
            g.tri(b, c, d);
        }
    }
    for top in [true, false] {
        let radius = if top { rt } else { rb };
        if radius <= 0.0 {
            continue;
        }
        let sign = if top { 1.0 } else { -1.0 };
        let mut centres = Vec::new();
        for x in 1..=radial {
            centres.push(g.push(v3(0.0, hh * sign, 0.0), v3(0.0, sign, 0.0), [0.5, 0.5]));
            let _ = x;
        }
        let mut ring = Vec::new();
        for x in 0..=radial {
            let u = x as f32 / radial as f32;
            let (s, c) = (u * 2.0 * PI).sin_cos();
            ring.push(g.push(v3(radius * s, hh * sign, radius * c), v3(0.0, sign, 0.0), [c * 0.5 + 0.5, s * 0.5 * sign + 0.5]));
        }
        for x in 0..radial as usize {
            let (c, i) = (centres[x], ring[x]);
            if top {
                g.tri(i, ring[x + 1], c);
            } else {
                g.tri(ring[x + 1], i, c);
            }
        }
    }
    g
}

/// BoxGeometry(1, 1, 1).
pub fn cube() -> Geo {
    let mut g = Geo::default();
    // (u axis, v axis, normal) per face, as three.js's buildPlane
    let faces: [(V3, V3, V3); 6] = [
        (v3(0.0, 0.0, -1.0), v3(0.0, -1.0, 0.0), v3(1.0, 0.0, 0.0)),
        (v3(0.0, 0.0, 1.0), v3(0.0, -1.0, 0.0), v3(-1.0, 0.0, 0.0)),
        (v3(1.0, 0.0, 0.0), v3(0.0, 0.0, 1.0), v3(0.0, 1.0, 0.0)),
        (v3(1.0, 0.0, 0.0), v3(0.0, 0.0, -1.0), v3(0.0, -1.0, 0.0)),
        (v3(1.0, 0.0, 0.0), v3(0.0, -1.0, 0.0), v3(0.0, 0.0, 1.0)),
        (v3(-1.0, 0.0, 0.0), v3(0.0, -1.0, 0.0), v3(0.0, 0.0, -1.0)),
    ];
    for (u, v, n) in faces {
        let base = g.pos.len() as u32;
        for iy in 0..2 {
            for ix in 0..2 {
                let x = ix as f32 - 0.5;
                let y = iy as f32 - 0.5;
                let p = u * x + v * y + n * 0.5;
                g.push(p, n, [ix as f32, 1.0 - iy as f32]);
            }
        }
        let (a, b, c, d) = (base, base + 2, base + 3, base + 1);
        // keep the outward face counter-clockwise
        let pa = g.pos[a as usize];
        let pb = g.pos[b as usize];
        let pd = g.pos[d as usize];
        let e1 = v3(pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]);
        let e2 = v3(pd[0] - pa[0], pd[1] - pa[1], pd[2] - pa[2]);
        if e1.cross(e2).dot(n) > 0.0 {
            g.tri(a, b, d);
            g.tri(b, c, d);
        } else {
            g.tri(a, d, b);
            g.tri(b, d, c);
        }
    }
    g
}

/// PlaneGeometry(w, h): in XY, facing +z.
pub fn plane(w: f32, h: f32) -> Geo {
    let mut g = Geo::default();
    for iy in 0..2 {
        for ix in 0..2 {
            let x = ix as f32 * w - w / 2.0;
            let y = h / 2.0 - iy as f32 * h;
            g.push(v3(x, y, 0.0), v3(0.0, 0.0, 1.0), [ix as f32, 1.0 - iy as f32]);
        }
    }
    g.tri(0, 2, 1);
    g.tri(2, 3, 1);
    g
}

/// TorusGeometry(radius, tube, radialSegments, tubularSegments, arc).
pub fn torus(r: f32, tube: f32, radial: u32, tubular: u32, arc: f32) -> Geo {
    let mut g = Geo::default();
    for j in 0..=radial {
        for i in 0..=tubular {
            let u = i as f32 / tubular as f32 * arc;
            let v = j as f32 / radial as f32 * PI * 2.0;
            let p = v3((r + tube * v.cos()) * u.cos(), (r + tube * v.cos()) * u.sin(), tube * v.sin());
            let c = v3(r * u.cos(), r * u.sin(), 0.0);
            g.push(p, (p - c).norm(), [i as f32 / tubular as f32, j as f32 / radial as f32]);
        }
    }
    for j in 1..=radial {
        for i in 1..=tubular {
            let a = (tubular + 1) * j + i - 1;
            let b = (tubular + 1) * (j - 1) + i - 1;
            let c = (tubular + 1) * (j - 1) + i;
            let d = (tubular + 1) * j + i;
            g.tri(a, b, d);
            g.tri(b, c, d);
        }
    }
    g
}

/// The mockup's `painted`: a sphere of radius `r`, reshaped and coloured
/// vertex by vertex. Both closures get the point on the unit sphere.
pub fn painted(r: f32, shape: impl Fn(f32, f32, f32) -> V3, paint: impl Fn(f32, f32, f32) -> V3) -> Geo {
    // fine enough that a patch's edge (the belly, the face) is a smooth
    // curve, not steps along the mesh's lines
    let mut g = sphere(r, 120, 90, 0.0, PI * 2.0, 0.0, PI);
    for i in 0..g.pos.len() {
        let [x, y, z] = g.pos[i];
        let (x, y, z) = (x / r, y / r, z / r);
        g.col[i] = paint(x, y, z).arr();
        let q = shape(x, y, z);
        g.pos[i] = [q.x * r, q.y * r, q.z * r];
    }
    g.compute_normals();
    g
}

/// A prism from a flat outline in XY, `depth` deep along +z (the roof).
pub fn extrude(outline: &[(f32, f32)], depth: f32) -> Geo {
    let mut g = Geo::default();
    let n = outline.len();
    // the two caps (the outline is convex, counter-clockwise)
    for (z, nz) in [(depth, 1.0f32), (0.0, -1.0)] {
        let base = g.pos.len() as u32;
        for &(x, y) in outline {
            g.push(v3(x, y, z), v3(0.0, 0.0, nz), [x, y]);
        }
        for i in 1..n as u32 - 1 {
            if nz > 0.0 {
                g.tri(base, base + i, base + i + 1);
            } else {
                g.tri(base, base + i + 1, base + i);
            }
        }
    }
    // the sides
    for i in 0..n {
        let (a, b) = (outline[i], outline[(i + 1) % n]);
        let e = v3(b.0 - a.0, b.1 - a.1, 0.0);
        let nn = v3(e.y, -e.x, 0.0).norm();
        let base = g.pos.len() as u32;
        g.push(v3(a.0, a.1, 0.0), nn, [0.0, 0.0]);
        g.push(v3(b.0, b.1, 0.0), nn, [1.0, 0.0]);
        g.push(v3(b.0, b.1, depth), nn, [1.0, 1.0]);
        g.push(v3(a.0, a.1, depth), nn, [0.0, 1.0]);
        g.tri(base, base + 1, base + 2);
        g.tri(base, base + 2, base + 3);
    }
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outward(g: &Geo) -> f32 {
        // the share of triangles whose winding faces away from the centre
        let mut out = 0;
        for t in g.idx.chunks(3) {
            let p = |i: u32| {
                let q = g.pos[i as usize];
                v3(q[0], q[1], q[2])
            };
            let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
            let n = (b - a).cross(c - a);
            let mid = (a + b + c) * (1.0 / 3.0);
            if n.dot(mid) > 0.0 {
                out += 1;
            }
        }
        out as f32 / (g.idx.len() / 3) as f32
    }

    #[test]
    fn closed_shapes_wind_outward() {
        assert!(outward(&sphere(1.0, 32, 24, 0.0, PI * 2.0, 0.0, PI)) > 0.99);
        assert!(outward(&cube()) > 0.99);
        assert!(outward(&cylinder(1.0, 1.0, 1.0, 24)) > 0.99);
        assert!(outward(&cylinder(0.0, 1.0, 1.0, 24)) > 0.95);
        let p = painted(0.43, |x, y, z| v3(x, y, z), |_, _, _| v3(1.0, 1.0, 1.0));
        assert!(outward(&p) > 0.99);
    }

    #[test]
    fn a_hemisphere_is_the_top_half() {
        let h = sphere(1.0, 28, 14, 0.0, PI * 2.0, 0.0, PI * 0.5);
        assert!(h.pos.iter().all(|p| p[1] >= -1e-5));
    }

    #[test]
    fn painted_normals_point_out() {
        // (the poles' few vertices share a point, so their normals average)
        let p = painted(0.43, |x, y, z| v3(x * 1.1, y, z), |_, _, _| v3(1.0, 0.0, 0.0));
        assert!(outward(&p) > 0.99);
    }
}
