//! A small scene graph: nodes with position, rotation and scale, each maybe
//! carrying a shape and a material, as the mockup's three.js groups and
//! meshes. A frame walks it once and hands the renderer flat lists of
//! instances, one list per shape.

use super::math::{lin, v3, M4, V3};
use super::mesh::{self, Geo};
use std::collections::HashMap;
use std::f32::consts::PI;
use std::sync::{Arc, Mutex, OnceLock};

/// What a surface is made of (MeshStandardMaterial's parts the mockup uses).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat {
    /// Linear colour.
    pub col: V3,
    pub rough: f32,
    /// Linear emissive colour times its intensity.
    pub emi: V3,
    pub kind: Surface,
    /// Bump strength for feathers.
    pub bump: f32,
    /// Multiply by the shape's vertex colours.
    pub vcol: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Plain = 0,
    Feather = 1,
    Unlit = 2,
    /// Wallpaper: pattern 0 stripes, 1 dots, 2 diamonds, 3 tiles, 4 plain.
    Wall0 = 10,
    Wall1 = 11,
    Wall2 = 12,
    Wall3 = 13,
    Wall4 = 14,
    Floor = 20,
    Painting = 21,
}

impl Mat {
    /// The mockup's `mat(c, {r})`.
    pub fn of(hex: u32, rough: f32) -> Mat {
        Mat { col: lin(hex), rough, emi: V3::default(), kind: Surface::Plain, bump: 0.0, vcol: false }
    }
    pub fn lin(col: V3, rough: f32) -> Mat {
        Mat { col, rough, emi: V3::default(), kind: Surface::Plain, bump: 0.0, vcol: false }
    }
    /// With feathers (`{f:1}`): bumps and a rim of light.
    pub fn feather(mut self, bump: f32) -> Mat {
        self.kind = Surface::Feather;
        self.bump = bump;
        self
    }
    pub fn glow(mut self, hex: u32, k: f32) -> Mat {
        self.emi = lin(hex) * k;
        self
    }
    pub fn with(mut self, kind: Surface) -> Mat {
        self.kind = kind;
        self
    }
}

impl Default for Mat {
    fn default() -> Self {
        Mat::of(0xffffff, 0.62)
    }
}

/// The shared shapes every model uses; anything else is registered.
pub const SPHERE: u32 = 0;
pub const CONE: u32 = 1;
pub const TUBE: u32 = 2;
pub const BOX: u32 = 3;
pub const HEMI: u32 = 4;

/// Every shape the renderer may be asked to draw, by id.
pub struct Bank {
    pub geos: Vec<Arc<Geo>>,
    keyed: HashMap<String, u32>,
}

fn bank() -> &'static Mutex<Bank> {
    static B: OnceLock<Mutex<Bank>> = OnceLock::new();
    B.get_or_init(|| {
        let geos = vec![
            Arc::new(mesh::sphere(1.0, 32, 24, 0.0, PI * 2.0, 0.0, PI)),
            Arc::new(mesh::cylinder(0.0, 1.0, 1.0, 24)),
            Arc::new(mesh::cylinder(1.0, 1.0, 1.0, 24)),
            Arc::new(mesh::cube()),
            Arc::new(mesh::sphere(1.0, 28, 14, 0.0, PI * 2.0, 0.0, PI * 0.5)),
        ];
        Mutex::new(Bank { geos, keyed: HashMap::new() })
    })
}

/// A shape made once for `key` and kept (tori, painted bodies, the roof).
pub fn shape(key: &str, make: impl FnOnce() -> Geo) -> u32 {
    let mut b = bank().lock().unwrap();
    if let Some(id) = b.keyed.get(key) {
        return *id;
    }
    let id = b.geos.len() as u32;
    b.geos.push(Arc::new(make()));
    b.keyed.insert(key.to_string(), id);
    id
}

pub fn torus(r: f32, tube: f32, radial: u32, tubular: u32, arc: f32) -> u32 {
    shape(&format!("torus:{r}:{tube}:{radial}:{tubular}:{arc}"), || mesh::torus(r, tube, radial, tubular, arc))
}

pub fn plane(w: f32, h: f32) -> u32 {
    shape(&format!("plane:{w}:{h}"), || mesh::plane(w, h))
}

/// The shapes registered so far, from `from` on (for the renderer to upload).
pub fn geos_from(from: usize) -> Vec<Arc<Geo>> {
    bank().lock().unwrap().geos[from..].to_vec()
}

pub fn geo_count() -> usize {
    bank().lock().unwrap().geos.len()
}

#[derive(Clone, Debug)]
pub struct Node {
    pub parent: Option<usize>,
    pub pos: V3,
    pub rot: V3,
    pub scale: V3,
    pub visible: bool,
    pub geo: Option<u32>,
    pub mat: Mat,
    pub cast: bool,
}

/// A set of nodes; the first is its root.
#[derive(Clone, Debug, Default)]
pub struct Model {
    pub nodes: Vec<Node>,
}

pub const ONE: V3 = v3(1.0, 1.0, 1.0);

impl Model {
    pub fn new() -> Model {
        let mut m = Model::default();
        m.group(None, V3::default());
        m
    }
    /// An empty group under `parent`.
    pub fn group(&mut self, parent: Option<usize>, pos: V3) -> usize {
        self.nodes.push(Node { parent, pos, rot: V3::default(), scale: ONE, visible: true, geo: None, mat: Mat::default(), cast: true });
        self.nodes.len() - 1
    }
    /// A shape under `parent` at `pos`.
    pub fn mesh(&mut self, parent: usize, geo: u32, mat: Mat, pos: V3) -> usize {
        self.nodes.push(Node { parent: Some(parent), pos, rot: V3::default(), scale: ONE, visible: true, geo: Some(geo), mat, cast: true });
        self.nodes.len() - 1
    }
    pub fn ball(&mut self, p: usize, m: Mat, x: f32, y: f32, z: f32, a: f32, b: f32, c: f32) -> usize {
        let i = self.mesh(p, SPHERE, m, v3(x, y, z));
        self.nodes[i].scale = v3(a, b, c);
        i
    }
    pub fn cone(&mut self, p: usize, m: Mat, x: f32, y: f32, z: f32, r: f32, h: f32) -> usize {
        let i = self.mesh(p, CONE, m, v3(x, y, z));
        self.nodes[i].scale = v3(r, h, r);
        i
    }
    pub fn tube(&mut self, p: usize, m: Mat, x: f32, y: f32, z: f32, r: f32, h: f32) -> usize {
        let i = self.mesh(p, TUBE, m, v3(x, y, z));
        self.nodes[i].scale = v3(r, h, r);
        i
    }
    pub fn cube(&mut self, p: usize, m: Mat, x: f32, y: f32, z: f32, a: f32, b: f32, c: f32) -> usize {
        let i = self.mesh(p, BOX, m, v3(x, y, z));
        self.nodes[i].scale = v3(a, b, c);
        i
    }
    pub fn rot(&mut self, i: usize, x: f32, y: f32, z: f32) -> usize {
        self.nodes[i].rot = v3(x, y, z);
        i
    }
    pub fn rx(&mut self, i: usize, x: f32) -> usize {
        self.nodes[i].rot.x = x;
        i
    }
    pub fn ry(&mut self, i: usize, y: f32) -> usize {
        self.nodes[i].rot.y = y;
        i
    }
    pub fn rz(&mut self, i: usize, z: f32) -> usize {
        self.nodes[i].rot.z = z;
        i
    }
    pub fn no_shadow(&mut self, i: usize) -> usize {
        self.nodes[i].cast = false;
        i
    }

    /// Every node's world matrix and whether it shows, parents first.
    pub fn world(&self, base: &M4) -> Vec<(M4, bool)> {
        let mut out: Vec<(M4, bool)> = Vec::with_capacity(self.nodes.len());
        for n in &self.nodes {
            let local = M4::trs(n.pos, n.rot, n.scale);
            let (pm, pv) = match n.parent {
                Some(p) => out[p],
                None => (*base, true),
            };
            out.push((pm.mul(&local), pv && n.visible));
        }
        out
    }
}

/// One drawn copy of a shape: its matrix and material, packed for the GPU.
pub const INST_FLOATS: usize = 28;

#[derive(Default, Clone)]
pub struct Frame {
    /// Instances per shape id, for the colour pass.
    pub draw: HashMap<u32, Vec<f32>>,
    /// The same for the shadow pass (only what casts).
    pub cast: HashMap<u32, Vec<f32>>,
}

impl Frame {
    pub fn add(&mut self, m: &Model, base: &M4) {
        for (n, (w, vis)) in m.nodes.iter().zip(m.world(base)) {
            let (Some(g), true) = (n.geo, vis) else { continue };
            self.push(g, &w, &n.mat, n.cast);
        }
    }
    pub fn push(&mut self, geo: u32, w: &M4, mat: &Mat, cast: bool) {
        let mut v = [0.0f32; INST_FLOATS];
        v[..16].copy_from_slice(&w.0);
        v[16..20].copy_from_slice(&[mat.col.x, mat.col.y, mat.col.z, mat.rough]);
        v[20..24].copy_from_slice(&[mat.emi.x, mat.emi.y, mat.emi.z, mat.kind as i32 as f32]);
        v[24..28].copy_from_slice(&[mat.bump, if mat.vcol { 1.0 } else { 0.0 }, 0.0, 0.0]);
        self.draw.entry(geo).or_default().extend_from_slice(&v);
        if cast {
            self.cast.entry(geo).or_default().extend_from_slice(&v);
        }
    }
    pub fn count(&self) -> usize {
        self.draw.values().map(|v| v.len() / INST_FLOATS).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn children_follow_their_parents() {
        let mut m = Model::new();
        let g = m.group(Some(0), v3(1.0, 0.0, 0.0));
        m.nodes[g].scale = v3(2.0, 2.0, 2.0);
        let b = m.ball(g, Mat::default(), 0.5, 0.0, 0.0, 1.0, 1.0, 1.0);
        let w = m.world(&M4::IDENTITY);
        let p = w[b].0.point(V3::default());
        assert!((p.x - 2.0).abs() < 1e-5);
    }

    #[test]
    fn hidden_groups_hide_their_children() {
        let mut m = Model::new();
        let g = m.group(Some(0), V3::default());
        m.ball(g, Mat::default(), 0.0, 0.0, 0.0, 1.0, 1.0, 1.0);
        m.nodes[g].visible = false;
        let mut f = Frame::default();
        f.add(&m, &M4::IDENTITY);
        assert_eq!(f.count(), 0);
    }

    #[test]
    fn shapes_are_made_once_per_key() {
        let a = torus(0.3, 0.05, 12, 40, PI * 2.0);
        let b = torus(0.3, 0.05, 12, 40, PI * 2.0);
        assert_eq!(a, b);
        assert!(geos_from(a as usize).len() >= 1);
    }
}
