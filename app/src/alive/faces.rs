//! Small faces made from the 3D bird: drawn once for each bird, look and
//! size, read back, and shown as plain pictures in lists, chats, cards and
//! menus. Never live 3D: a list of fifty agents costs fifty pictures, made
//! a few a frame, and nothing after that.

use super::bird::{Bird, Look, Outfit, Pose};
use super::math::{v3, M4, V3};
use super::{gl, scene, world, STAGE};
use eframe::egui_glow;
use egui::{ColorImage, TextureHandle, TextureOptions};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// A face: which bird, its look, asleep or awake, and its size in pixels.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Key {
    pub seed: u64,
    pub palette: usize,
    pub outfit: Outfit,
    pub resting: bool,
    pub px: u32,
    /// None for a face; the pose for a whole bird.
    pub body: Option<Pose>,
    /// The Library's bookcase instead of a bird: books, evening in 14ths,
    /// its size in pixels (the picture is that wide and tall) and shelves.
    pub shelf: Option<(u16, u8, u16, u16, u8)>,
}

type Made = Arc<Mutex<Vec<(Key, ColorImage)>>>;

thread_local! {
    static TEX: RefCell<HashMap<Key, TextureHandle>> = RefCell::new(HashMap::new());
    static WANT: RefCell<HashSet<Key>> = RefCell::new(HashSet::new());
    static MADE: Made = Arc::new(Mutex::new(Vec::new()));
    /// Each agent's look, by seed and colour (faces are asked for by those).
    static LOOKS: RefCell<HashMap<(u64, usize), Look>> = RefCell::new(HashMap::new());
    /// The app's context, for pictures asked for while drawing a scene.
    static CTX: RefCell<Option<egui::Context>> = const { RefCell::new(None) };
}

/// Tell the faces what each agent wears (once a frame, from the agents).
pub fn note_look(seed: u64, palette: usize, look: Look) {
    LOOKS.with(|l| {
        l.borrow_mut().insert((seed, palette), look);
    });
}

fn look_for(seed: u64, palette: usize) -> Look {
    LOOKS.with(|l| l.borrow().get(&(seed, palette)).copied()).unwrap_or_else(|| {
        // a bird nobody has yet (the picker in the new-agent form)
        let mut l = super::look_of(seed, palette, Some("none"), 0, "");
        l.outfit = Outfit::None;
        l
    })
}

/// The face for this bird at `d` points across, if it's been made; asked
/// for otherwise (the flat face stands in for a frame or two).
pub fn face(ctx: &egui::Context, seed: u64, palette: usize, resting: bool, d: f32) -> Option<TextureHandle> {
    let look = look_for(seed, palette);
    let ppp = ctx.pixels_per_point();
    // sizes in steps, so a list resized by a pixel doesn't make new faces
    let px = (((d * ppp) / 16.0).ceil() * 16.0).clamp(32.0, 256.0) as u32;
    let key = Key { seed, palette, outfit: look.outfit, resting, px, body: None, shelf: None };
    picture(ctx, key)
}

/// A made picture, or None and asked for.
fn picture(ctx: &egui::Context, key: Key) -> Option<TextureHandle> {
    if let Some(t) = TEX.with(|t| t.borrow().get(&key).cloned()) {
        return Some(t);
    }
    // anything finished since the last frame becomes a texture now
    let made: Vec<(Key, ColorImage)> = MADE.with(|m| std::mem::take(&mut *m.lock().unwrap()));
    for (k, img) in made {
        let t = ctx.load_texture(format!("bird-face-{k:?}"), img, TextureOptions::LINEAR);
        TEX.with(|tx| tx.borrow_mut().insert(k, t));
        WANT.with(|w| w.borrow_mut().remove(&k));
    }
    if let Some(t) = TEX.with(|t| t.borrow().get(&key).cloned()) {
        return Some(t);
    }
    WANT.with(|w| w.borrow_mut().insert(key));
    ctx.request_repaint();
    None
}

/// How many faces are waiting to be made.
pub fn waiting() -> usize {
    WANT.with(|w| w.borrow().len())
}

/// The pose a flat scene's bird stands for.
fn pose_for(act: crate::birds::Act, fly: bool) -> Pose {
    use crate::birds::Act;
    if fly {
        return Pose::Fly;
    }
    match act {
        Act::Work => Pose::Work,
        Act::Rest => Pose::Sleep,
        Act::Think => Pose::Think,
        Act::Talk => Pose::Talk,
        Act::Ask => Pose::Ask,
        Act::Idle => Pose::Tea,
    }
}

/// Draw a flat scene's bird as the 3D bird's picture: feet at (x, y), `s`
/// the flat bird's scale. False where 3D isn't working (or the picture
/// isn't made yet, for a frame or two): the flat bird is drawn then.
pub fn sprite_bird(c: &mut crate::canvas::Canvas, x: f32, y: f32, s: f32, kind: crate::birds::Kind, plum: crate::birds::Plumage, o: &crate::birds::Opts) -> bool {
    if !super::usable() {
        return false;
    }
    let Some(ctx) = CTX.with(|k| k.borrow().clone()) else { return false };
    // which colour, and which agent wears it (for its outfit)
    let Some(palette) = (0..crate::birds::PLUMAGE.len()).find(|&i| crate::canvas::hx(crate::birds::PLUMAGE[i].0) == plum.c) else { return false };
    let seed = LOOKS
        .with(|l| l.borrow().keys().filter(|(sd, p)| *p == palette && crate::birds::Kind::of(*sd) == kind).map(|(sd, _)| *sd).min())
        .unwrap_or(crate::birds::Kind::ALL.iter().position(|k| *k == kind).unwrap_or(0) as u64);
    let pose = pose_for(o.act, o.fly);
    // the flat bird stands about 86 units tall; the picture shows 1.4x the
    // 3D bird's height, its feet 13% up from the bottom
    let side = BODY_VIEW / BODY_TALL * 86.0 * s;
    let ppp = ctx.pixels_per_point();
    let scale = c.scale_now();
    let px = (((side * scale * ppp) / 16.0).ceil() * 16.0).clamp(32.0, 384.0) as u32;
    let look = look_for(seed, palette);
    let key = Key { seed, palette, outfit: look.outfit, resting: false, px, body: Some(pose), shelf: None };
    let Some(tex) = picture(&ctx, key) else { return false };
    // a slow breath, out of step with the others
    let calm = matches!(o.act, crate::birds::Act::Rest | crate::birds::Act::Idle);
    let breath = (o.t * if calm { 1.1 } else { 2.1 } + o.id * 1.7).sin() * 1.3 * s;
    let flip = o.dir < 0.0;
    let foot = BODY_FOOT * side;
    c.image(x - side * 0.5, y + foot - side + breath, side, side, tex.id(), flip);
    if o.letter {
        let d = if flip { -1.0 } else { 1.0 };
        c.save();
        c.translate(x + d * 38.0 * s, y - 62.0 * s);
        c.scale(s, s);
        c.rotate(0.1 * d);
        c.bx(-12.0, 0.0, 25.0, 17.0, 2.0, egui::Color32::WHITE);
        c.line(&[(-11.0, 1.0), (0.5, 10.0), (12.0, 1.0)], 1.5, crate::canvas::hx(0xb8b3aa), false);
        c.restore();
    }
    true
}

/// A whole bird's picture: how much taller the view is than the bird, and
/// how far up from the bottom its feet stand.
const BODY_TALL: f32 = 1.12;
const BODY_VIEW: f32 = 1.55;
const BODY_FOOT: f32 = 0.13;

/// The scene for one picture: a face (head and shoulders), or a whole bird
/// turned three-quarters, so which way it faces reads at a glance.
fn packet(key: &Key) -> gl::Packet {
    if let Some((books, eve, w, h, rows)) = key.shelf {
        return shelf_packet(books as usize, eve as f32 / 14.0, w as f32, h as f32, rows as usize);
    }
    let look = look_for(key.seed, key.palette);
    if let Some(pose) = key.body {
        let mut b = Bird::new(look, (key.seed % 97) as f32 * 0.37);
        b.set(pose, 0.0);
        b.tick(0.1, 4.0, None, true);
        let s = 1.24;
        let mut frame = scene::Frame::default();
        // turned to the right, so a flat scene's "facing right" holds
        frame.add(&b.model, &M4::trs(v3(0.0, 0.0, 0.0), v3(0.0, 0.62, 0.0), v3(s, s, s)));
        let tn = (24.0f32.to_radians() * 0.5).tan();
        let view_h = BODY_VIEW * BODY_TALL * s;
        // the feet BODY_FOOT up from the bottom
        let cy = view_h * (0.5 - BODY_FOOT);
        let target = v3(0.0, cy, 0.0);
        let cam = v3(0.0, cy + 0.25 * s, view_h / 2.0 / tn);
        let view = M4::look_at(cam, target, v3(0.0, 1.0, 0.0));
        let proj = M4::perspective(24.0, 1.0, 0.1, 40.0);
        let light = world::light(0.0, &[], v3(0.0, 0.8, 0.0), 1.4);
        return gl::Packet { frame, view, proj, cam, light, shadow_size: 512 };
    }
    let mut b = Bird::new(look, (key.seed % 97) as f32 * 0.37);
    b.set(if key.resting { Pose::Sleep } else { Pose::Talk }, 0.0);
    // settle the springs on the pose, then hold still
    b.tick(0.1, 4.0, None, true);
    let s = 1.24;
    let mut frame = scene::Frame::default();
    frame.add(&b.model, &M4::trs(v3(0.0, 0.0, 0.0), v3(0.0, 0.0, 0.0), v3(s, s, s)));
    let tn = (28.0f32.to_radians() * 0.5).tan();
    // the head and a little of the body, the hat in, the bird a touch
    // turned so its beak shows
    let tall = 1.12 * s;
    // a heron holds its head higher than the frame's middle
    let lift = (b.height() - 1.4).max(0.0) * 1.2;
    let target = v3(0.0, (0.92 + lift) * s, 0.0);
    let cam = v3(0.18, (1.0 + lift) * s, tall / 2.0 / tn);
    let view = M4::look_at(cam, target, v3(0.0, 1.0, 0.0));
    let proj = M4::perspective(28.0, 1.0, 0.1, 40.0);
    let light = world::light(0.0, &[], v3(0.0, 0.8, 0.0), 1.4);
    gl::Packet { frame, view, proj, cam, light, shadow_size: 512 }
}

/// Make a few waiting faces this frame (call once a frame, after the UI).
pub fn make(ctx: &egui::Context) {
    CTX.with(|k| {
        let mut k = k.borrow_mut();
        if k.is_none() {
            *k = Some(ctx.clone());
        }
    });
    let keys: Vec<Key> = WANT.with(|w| w.borrow().iter().take(4).copied().collect());
    if keys.is_empty() {
        return;
    }
    let jobs: Vec<(Key, gl::Packet)> = keys.iter().map(|k| (*k, packet(k))).collect();
    let shared = STAGE.with(|s| s.borrow().gl.clone());
    let made = MADE.with(|m| m.clone());
    let cb = egui_glow::CallbackFn::new(move |_info, painter| {
        let glc = painter.gl();
        let Ok(mut slot) = shared.lock() else { return };
        if slot.is_none() {
            *slot = Some(gl::Renderer::new(glc));
        }
        let Some(Ok(r)) = slot.as_mut() else { return };
        for (k, p) in &jobs {
            let (pw, ph) = k.shelf.map_or((k.px as i32, k.px as i32), |s| (s.2 as i32, s.3 as i32));
            match r.snap(glc, p, pw, ph) {
                Ok(px) if px.len() == (pw * ph * 4) as usize => {
                    let img = ColorImage::from_rgba_premultiplied([pw as usize, ph as usize], &px);
                    made.lock().unwrap().push((*k, img));
                }
                _ => {}
            }
        }
        unsafe {
            use eframe::glow::HasContext;
            glc.bind_framebuffer(eframe::glow::FRAMEBUFFER, None);
        }
    });
    let px = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1.0, 1.0));
    ctx.layer_painter(egui::LayerId::background()).add(egui::PaintCallback { rect: px, callback: Arc::new(cb) });
    ctx.request_repaint();
}

// ------------------------------------------------------------ the bookcase

/// One shelf of books is this tall in the scene (the picture's height is
/// the shelves' height).
const SHELF_H: f32 = 1.0;

/// A book's thickness, height (both in shelf heights) and colour, the same
/// every time for the same place on the shelf.
fn book(i: usize) -> (f32, f32, u32) {
    let r = |k: f32| {
        let x = ((i as f32 + 1.0) * 12.9898 + k * 78.233).sin() * 43758.547;
        x - x.floor()
    };
    let colours = [0xe8654a, 0xf5c344, 0xfff3da, 0x28566b, 0x8fbf5a, 0xd2567a, 0x6fa8dc, 0xc9884e];
    (0.2 + r(1.0) * 0.16, 0.5 + r(2.0) * 0.28, colours[(r(3.0) * colours.len() as f32) as usize % colours.len()])
}

fn shelf_packet(books: usize, eve: f32, wpx: f32, hpx: f32, rows: usize) -> gl::Packet {
    use scene::{Mat, BOX};
    let tall = SHELF_H * rows as f32;
    let wide = tall * wpx / hpx;
    let mut f = scene::Frame::default();
    let cube = |f: &mut scene::Frame, p: V3, r: V3, s: V3, m: Mat| f.push(BOX, &M4::trs(p, r, s), &m, true);
    // the wall behind, the house's teal, and the board the books stand on
    cube(&mut f, v3(0.0, tall * 0.5, -0.34), v3(0.0, 0.0, 0.0), v3(wide + 4.0, tall + 3.0, 0.1), Mat::of(0x3f9c8f, 0.9));
    let edge = 0.28;
    // the last 64 pixels may be cut off the picture on screen: no book there
    let usable = wide - 64.0 / hpx * tall - edge * 2.0;
    let mut left = books;
    // where the books end on the bottom shelf, for the lamp
    let mut end = -wide / 2.0 + edge;
    for row in 0..rows {
        let y0 = row as f32 * SHELF_H + 0.08;
        cube(&mut f, v3(0.0, y0 - 0.04, -0.04), v3(0.0, 0.0, 0.0), v3(wide + 4.0, 0.08, 0.6), Mat::of(0xa0673d, 0.95));
        let mut x = -wide / 2.0 + edge;
        let mut i = row * 997;
        while left > 0 {
            let (t, bh, col) = book(i);
            let bh = bh * SHELF_H;
            if x + t - (-wide / 2.0 + edge) > usable {
                break;
            }
            let lean = left == 1 && i % 3 == 0;
            let (cx, rz) = if lean { (x + t / 2.0 + bh * 0.12, -0.24) } else { (x + t / 2.0, 0.0) };
            let cy = y0 + bh / 2.0 - if lean { bh * 0.02 } else { 0.0 };
            cube(&mut f, v3(cx, cy, 0.0), v3(0.0, 0.0, rz), v3(t, bh, 0.42), Mat::of(col, 0.55));
            // a label band across the spine
            cube(&mut f, v3(cx, cy + bh * 0.22, 0.212), v3(0.0, 0.0, rz), v3(t * 0.7, bh * 0.07, 0.01), Mat::of(0xfffaf0, 0.8));
            x += t + 0.03 + if lean { bh * 0.25 } else { 0.0 };
            i += 1;
            left -= 1;
        }
        // a wooden book end after the last book, so the row ends on purpose
        if x > -wide / 2.0 + edge {
            cube(&mut f, v3(x + 0.06, y0 + 0.2, 0.0), v3(0.0, 0.0, 0.0), v3(0.07, 0.4, 0.36), Mat::of(0x8d5432, 0.9));
        }
        if row == 0 {
            end = x;
        }
    }
    // a little from above, so the tops of the books and the board show
    let fovy: f32 = 9.0;
    let tn = (fovy.to_radians() * 0.5).tan();
    let target = v3(0.0, tall * 0.5, 0.0);
    let dist = (tall * 0.5) / tn * 1.02;
    let cam = v3(0.0, tall * 0.5 + dist * 0.12, dist);
    let view = M4::look_at(cam, target, v3(0.0, 1.0, 0.0));
    let proj = M4::perspective(fovy, wpx / hpx, 0.5, dist * 3.0);
    // in the evening a warm lamp over the books
    let lamps = [v3((-wide / 2.0 + edge + end) / 2.0, tall + 0.5, 1.0)];
    let light = world::light(eve, &lamps, v3(0.0, tall * 0.5, 0.0), (wide * 0.5 + 1.0).max(2.0));
    gl::Packet { frame: f, view, proj, cam, light, shadow_size: 2048 }
}
