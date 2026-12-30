//! The little vector and matrix maths the 3D house needs: column-major
//! 4x4 matrices in the same conventions as three.js (and OpenGL), so the
//! mockup's numbers port across unchanged.

use std::ops::{Add, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

pub const fn v3(x: f32, y: f32, z: f32) -> V3 {
    V3 { x, y, z }
}

impl V3 {
    pub fn dot(self, o: V3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn cross(self, o: V3) -> V3 {
        v3(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
    }
    pub fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
    pub fn norm(self) -> V3 {
        let l = self.len();
        if l > 1e-12 { self * (1.0 / l) } else { v3(0.0, 1.0, 0.0) }
    }
    pub fn lerp(self, o: V3, t: f32) -> V3 {
        self + (o - self) * t
    }
    pub fn arr(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }
}

impl Add for V3 {
    type Output = V3;
    fn add(self, o: V3) -> V3 {
        v3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl Sub for V3 {
    type Output = V3;
    fn sub(self, o: V3) -> V3 {
        v3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}
impl Mul<f32> for V3 {
    type Output = V3;
    fn mul(self, k: f32) -> V3 {
        v3(self.x * k, self.y * k, self.z * k)
    }
}
impl Neg for V3 {
    type Output = V3;
    fn neg(self) -> V3 {
        v3(-self.x, -self.y, -self.z)
    }
}

/// Column-major: element (row r, column c) is `m[c * 4 + r]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct M4(pub [f32; 16]);

impl Default for M4 {
    fn default() -> Self {
        M4::IDENTITY
    }
}

impl M4 {
    pub const IDENTITY: M4 = M4([1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]);

    pub fn mul(&self, b: &M4) -> M4 {
        let a = &self.0;
        let b = &b.0;
        let mut o = [0.0f32; 16];
        for c in 0..4 {
            for r in 0..4 {
                o[c * 4 + r] = a[r] * b[c * 4] + a[4 + r] * b[c * 4 + 1] + a[8 + r] * b[c * 4 + 2] + a[12 + r] * b[c * 4 + 3];
            }
        }
        M4(o)
    }

    /// Translation, rotation (Euler XYZ, as three.js) and scale, composed
    /// as T * R * S.
    pub fn trs(p: V3, r: V3, s: V3) -> M4 {
        let (sx, cx) = r.x.sin_cos();
        let (sy, cy) = r.y.sin_cos();
        let (sz, cz) = r.z.sin_cos();
        // three.js makeRotationFromEuler, order XYZ
        let (ae, af, be, bf) = (cx * cz, cx * sz, sx * cz, sx * sz);
        let m11 = cy * cz;
        let m12 = -cy * sz;
        let m13 = sy;
        let m21 = af + be * sy;
        let m22 = ae - bf * sy;
        let m23 = -sx * cy;
        let m31 = bf - ae * sy;
        let m32 = be + af * sy;
        let m33 = cx * cy;
        M4([
            m11 * s.x, m21 * s.x, m31 * s.x, 0.0, //
            m12 * s.y, m22 * s.y, m32 * s.y, 0.0, //
            m13 * s.z, m23 * s.z, m33 * s.z, 0.0, //
            p.x, p.y, p.z, 1.0,
        ])
    }

    pub fn translate(p: V3) -> M4 {
        M4::trs(p, V3::default(), v3(1.0, 1.0, 1.0))
    }

    pub fn point(&self, p: V3) -> V3 {
        let m = &self.0;
        v3(m[0] * p.x + m[4] * p.y + m[8] * p.z + m[12], m[1] * p.x + m[5] * p.y + m[9] * p.z + m[13], m[2] * p.x + m[6] * p.y + m[10] * p.z + m[14])
    }

    /// A point through a projection: normalised device coordinates.
    pub fn project(&self, p: V3) -> V3 {
        let m = &self.0;
        let w = m[3] * p.x + m[7] * p.y + m[11] * p.z + m[15];
        let q = self.point(p);
        let w = if w.abs() < 1e-9 { 1e-9 } else { w };
        q * (1.0 / w)
    }

    pub fn perspective(fovy_deg: f32, aspect: f32, near: f32, far: f32) -> M4 {
        let f = 1.0 / (fovy_deg.to_radians() * 0.5).tan();
        let nf = 1.0 / (near - far);
        M4([f / aspect, 0.0, 0.0, 0.0, 0.0, f, 0.0, 0.0, 0.0, 0.0, (far + near) * nf, -1.0, 0.0, 0.0, 2.0 * far * near * nf, 0.0])
    }

    /// A perspective with its centre moved by (`ox`, `oy`) in normalised
    /// device units, the way three.js's setViewOffset shifts the frame.
    pub fn perspective_off(fovy_deg: f32, aspect: f32, near: f32, far: f32, ox: f32, oy: f32) -> M4 {
        let mut m = M4::perspective(fovy_deg, aspect, near, far);
        m.0[8] = ox;
        m.0[9] = oy;
        m
    }

    pub fn ortho(l: f32, r: f32, b: f32, t: f32, n: f32, f: f32) -> M4 {
        M4([
            2.0 / (r - l), 0.0, 0.0, 0.0, //
            0.0, 2.0 / (t - b), 0.0, 0.0, //
            0.0, 0.0, -2.0 / (f - n), 0.0, //
            -(r + l) / (r - l), -(t + b) / (t - b), -(f + n) / (f - n), 1.0,
        ])
    }

    pub fn look_at(eye: V3, target: V3, up: V3) -> M4 {
        let f = (target - eye).norm();
        let mut s = f.cross(up);
        if s.len() < 1e-6 {
            s = f.cross(v3(0.0, 0.0, 1.0));
        }
        let s = s.norm();
        let u = s.cross(f);
        M4([s.x, u.x, -f.x, 0.0, s.y, u.y, -f.y, 0.0, s.z, u.z, -f.z, 0.0, -s.dot(eye), -u.dot(eye), f.dot(eye), 1.0])
    }

    pub fn inverse(&self) -> Option<M4> {
        let m = &self.0;
        let mut inv = [0.0f32; 16];
        inv[0] = m[5] * m[10] * m[15] - m[5] * m[11] * m[14] - m[9] * m[6] * m[15] + m[9] * m[7] * m[14] + m[13] * m[6] * m[11] - m[13] * m[7] * m[10];
        inv[4] = -m[4] * m[10] * m[15] + m[4] * m[11] * m[14] + m[8] * m[6] * m[15] - m[8] * m[7] * m[14] - m[12] * m[6] * m[11] + m[12] * m[7] * m[10];
        inv[8] = m[4] * m[9] * m[15] - m[4] * m[11] * m[13] - m[8] * m[5] * m[15] + m[8] * m[7] * m[13] + m[12] * m[5] * m[11] - m[12] * m[7] * m[9];
        inv[12] = -m[4] * m[9] * m[14] + m[4] * m[10] * m[13] + m[8] * m[5] * m[14] - m[8] * m[6] * m[13] - m[12] * m[5] * m[10] + m[12] * m[6] * m[9];
        inv[1] = -m[1] * m[10] * m[15] + m[1] * m[11] * m[14] + m[9] * m[2] * m[15] - m[9] * m[3] * m[14] - m[13] * m[2] * m[11] + m[13] * m[3] * m[10];
        inv[5] = m[0] * m[10] * m[15] - m[0] * m[11] * m[14] - m[8] * m[2] * m[15] + m[8] * m[3] * m[14] + m[12] * m[2] * m[11] - m[12] * m[3] * m[10];
        inv[9] = -m[0] * m[9] * m[15] + m[0] * m[11] * m[13] + m[8] * m[1] * m[15] - m[8] * m[3] * m[13] - m[12] * m[1] * m[11] + m[12] * m[3] * m[9];
        inv[13] = m[0] * m[9] * m[14] - m[0] * m[10] * m[13] - m[8] * m[1] * m[14] + m[8] * m[2] * m[13] + m[12] * m[1] * m[10] - m[12] * m[2] * m[9];
        inv[2] = m[1] * m[6] * m[15] - m[1] * m[7] * m[14] - m[5] * m[2] * m[15] + m[5] * m[3] * m[14] + m[13] * m[2] * m[7] - m[13] * m[3] * m[6];
        inv[6] = -m[0] * m[6] * m[15] + m[0] * m[7] * m[14] + m[4] * m[2] * m[15] - m[4] * m[3] * m[14] - m[12] * m[2] * m[7] + m[12] * m[3] * m[6];
        inv[10] = m[0] * m[5] * m[15] - m[0] * m[7] * m[13] - m[4] * m[1] * m[15] + m[4] * m[3] * m[13] + m[12] * m[1] * m[7] - m[12] * m[3] * m[5];
        inv[14] = -m[0] * m[5] * m[14] + m[0] * m[6] * m[13] + m[4] * m[1] * m[14] - m[4] * m[2] * m[13] - m[12] * m[1] * m[6] + m[12] * m[2] * m[5];
        inv[3] = -m[1] * m[6] * m[11] + m[1] * m[7] * m[10] + m[5] * m[2] * m[11] - m[5] * m[3] * m[10] - m[9] * m[2] * m[7] + m[9] * m[3] * m[6];
        inv[7] = m[0] * m[6] * m[11] - m[0] * m[7] * m[10] - m[4] * m[2] * m[11] + m[4] * m[3] * m[10] + m[8] * m[2] * m[7] - m[8] * m[3] * m[6];
        inv[11] = -m[0] * m[5] * m[11] + m[0] * m[7] * m[9] + m[4] * m[1] * m[11] - m[4] * m[3] * m[9] - m[8] * m[1] * m[7] + m[8] * m[3] * m[5];
        inv[15] = m[0] * m[5] * m[10] - m[0] * m[6] * m[9] - m[4] * m[1] * m[10] + m[4] * m[2] * m[9] + m[8] * m[1] * m[6] - m[8] * m[2] * m[5];
        let det = m[0] * inv[0] + m[1] * inv[4] + m[2] * inv[8] + m[3] * inv[12];
        if det.abs() < 1e-12 {
            return None;
        }
        let d = 1.0 / det;
        for v in inv.iter_mut() {
            *v *= d;
        }
        Some(M4(inv))
    }
}

pub fn clamp(v: f32, a: f32, b: f32) -> f32 {
    v.max(a).min(b)
}
pub fn clamp01(v: f32) -> f32 {
    clamp(v, 0.0, 1.0)
}
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
/// smoothstep from a to b (a may be greater than b, as in the mockup).
pub fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let x = clamp01((x - a) / (b - a));
    x * x * (3.0 - 2.0 * x)
}

/// A colour as three.js holds it: hex sRGB turned linear.
pub fn lin(hex: u32) -> V3 {
    let f = |c: u32| {
        let c = c as f32 / 255.0;
        if c < 0.04045 { c * 0.0773993808 } else { (c * 0.9478672986 + 0.0521327014).powf(2.4) }
    };
    v3(f((hex >> 16) & 255), f((hex >> 8) & 255), f(hex & 255))
}

pub fn to_srgb(c: f32) -> f32 {
    if c < 0.0031308 { c * 12.92 } else { 1.055 * c.powf(0.41666) - 0.055 }
}

/// The mockup's `shade`: mixed toward deep violet (k < 0) or white (k > 0),
/// in linear light, as THREE.Color.lerp does.
pub fn shade(hex: u32, k: f32) -> V3 {
    let to = if k < 0.0 { lin(0x1a1030) } else { lin(0xffffff) };
    lin(hex).lerp(to, k.abs())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: V3, b: V3) -> bool {
        (a - b).len() < 1e-4
    }

    #[test]
    fn rotation_order_matches_three() {
        // rotate x by 90 then nothing: +y goes to +z
        let m = M4::trs(V3::default(), v3(std::f32::consts::FRAC_PI_2, 0.0, 0.0), v3(1.0, 1.0, 1.0));
        assert!(close(m.point(v3(0.0, 1.0, 0.0)), v3(0.0, 0.0, 1.0)));
        // XYZ: z first, then y, then x (applied to the vector)
        let m = M4::trs(V3::default(), v3(0.3, 0.5, 0.7), v3(1.0, 1.0, 1.0));
        let rx = M4::trs(V3::default(), v3(0.3, 0.0, 0.0), v3(1.0, 1.0, 1.0));
        let ry = M4::trs(V3::default(), v3(0.0, 0.5, 0.0), v3(1.0, 1.0, 1.0));
        let rz = M4::trs(V3::default(), v3(0.0, 0.0, 0.7), v3(1.0, 1.0, 1.0));
        let p = v3(0.2, -1.0, 0.4);
        assert!(close(m.point(p), rx.mul(&ry).mul(&rz).point(p)));
    }

    #[test]
    fn inverse_undoes() {
        let m = M4::trs(v3(1.0, 2.0, 3.0), v3(0.2, 0.4, -0.3), v3(2.0, 0.5, 1.5));
        let i = m.inverse().unwrap();
        let p = v3(0.3, -0.7, 2.0);
        assert!(close(i.point(m.point(p)), p));
    }

    #[test]
    fn look_at_puts_the_target_ahead() {
        let v = M4::look_at(v3(0.0, 4.0, 19.0), v3(0.0, 4.0, 0.0), v3(0.0, 1.0, 0.0));
        let q = v.point(v3(0.0, 4.0, 0.0));
        assert!(close(q, v3(0.0, 0.0, -19.0)));
        let p = M4::perspective(28.0, 1.5, 0.1, 80.0).mul(&v).project(v3(0.0, 4.0, 0.0));
        assert!(p.x.abs() < 1e-5 && p.y.abs() < 1e-5 && p.z > -1.0 && p.z < 1.0);
    }

    #[test]
    fn colours_turn_linear_like_three() {
        let c = lin(0x808080);
        assert!((c.x - 0.21586).abs() < 1e-3);
        assert!((to_srgb(c.x) - 0.50196).abs() < 2e-3);
    }
}
