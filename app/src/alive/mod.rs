//! The living house: real 3D birds and rooms, drawn with the OpenGL that
//! egui already uses. Every pose still shows only what an agent is really
//! doing; when the GL here can't draw it, the 2D house takes over.

pub mod bird;
pub mod faces;
pub mod gl;
pub mod math;
pub mod mesh;
pub mod scene;
pub mod site;
pub mod world;

use bird::{Bird, Gaze, Look, Outfit, Pose};
use eframe::egui_glow;
use egui::{Pos2, Rect};
use math::{clamp, lerp, smooth, v3, M4, V3};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use world::{RoomSpec, RD, RH, RW};

/// A bird the scene draws: who, how it looks, what it's doing, and its room.
#[derive(Clone, Debug)]
pub struct Who {
    pub id: u64,
    pub look: Look,
    pub pose: Pose,
    pub room: usize,
    pub name: String,
    /// Out of its room (visiting the question card): not drawn there.
    pub away: bool,
    /// Finished jobs on its shelf, a result in its tray, its browser open.
    pub shelf: u32,
    pub tray: bool,
    pub web: bool,
    /// Writing a blind answer in a discussion: it turns away from the others.
    pub blind: bool,
}

/// What the camera looks at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shot {
    /// The whole house, `scroll` floors down from the top (0 at the top).
    House { scroll: f32 },
    /// Close in on one room.
    Room(usize),
    /// One bird alone on a clear background, standing `fill` of the view's
    /// height tall (the bird that flies out to the question card).
    Solo { fill: f32 },
    /// Everyone in a room at one table, in a row (two rows past five, the
    /// back row a step up), listeners turned to whoever is talking.
    Table,
    /// The project houses in `sites`, all of them in view, `gap` apart.
    Sites { gap: f32 },
    /// Inside one agent's room, alone: the first room of `rooms` and the
    /// first of `who`, the whole bird in view, and nothing of the house.
    Inside,
}

/// Where seat `i` of `n` stands at the table, in the table's own space.
pub fn table_spot(i: usize, n: usize) -> V3 {
    if n <= 5 {
        v3((i as f32 - (n as f32 - 1.0) / 2.0) * 0.95, 0.0, 0.0)
    } else {
        // alternate seats step back and up, so every face shows
        let back = i % 2 == 1;
        v3((i as f32 - (n as f32 - 1.0) / 2.0) * 0.6, if back { 0.62 } else { 0.0 }, if back { -0.95 } else { 0.0 })
    }
}

/// How wide the table's row is, end to end, for `n` seats.
fn table_width(n: usize) -> f32 {
    let n = n.max(1) as f32;
    if n <= 5.0 {
        n * 0.95
    } else {
        (n - 1.0) * 0.6 + 1.0
    }
}

pub struct In<'a> {
    /// Which view this is ("home", "room", "new"): each keeps its camera.
    pub key: &'static str,
    pub rooms: &'a [RoomSpec],
    pub who: &'a [Who],
    /// Project houses (projects.rs) instead of the home: `rooms` is empty
    /// then, and a bird's `room` counts six to a house.
    pub sites: &'a [site::Site],
    pub shot: Shot,
    pub eve: f32,
    /// Snow in winter, a string of lights in December.
    pub season: crate::daylight::Season,
    pub t: f32,
    pub dt: f32,
    /// Calm or Reduce Motion: held poses and cuts, nothing flies.
    pub still: bool,
    /// Calm (not Reduce Motion): held, but still breathing and blinking.
    pub gentle: bool,
    pub pointer: Option<Pos2>,
    pub clicked: Option<Pos2>,
}

#[derive(Default, Debug)]
pub struct Out {
    /// Each room's open front, on screen.
    pub rooms: Vec<Rect>,
    /// Each bird, roughly, on screen (by `who` index).
    pub birds: Vec<Rect>,
    /// The strip under each room of a project's house, for its name.
    pub bands: Vec<Rect>,
    /// Name plates: the room's top-left corner on screen and its scale.
    pub plates: Vec<(Pos2, f32)>,
    pub lively: bool,
    /// The things in the room in view that open something: "shelf",
    /// "tray", "window", on screen.
    pub things: Vec<(&'static str, Rect)>,
    /// The CPU time this frame's scene took, in milliseconds.
    pub cpu_ms: f32,
}

struct Slot {
    bird: Bird,
    hovered: bool,
    /// When a view last drew it (a bird out of every view is let go).
    seen: f32,
}

/// One place the house is shown (Home, an agent's room, the new-agent
/// form): its own rooms and camera, so switching doesn't make either jump.
#[derive(Default)]
struct View {
    rooms: Vec<RoomSpec>,
    /// The project houses it was built for, how far apart, and the snow.
    sites: (Vec<site::Site>, f32, bool),
    house: Option<world::House>,
    cam: Option<(V3, V3)>,
    /// The view's shape the camera was last aimed for.
    shape: f32,
    /// Until when the camera moves quickly (coming back out of a room).
    fast_until: f32,
}

struct Stage {
    views: HashMap<&'static str, View>,
    birds: HashMap<u64, Slot>,
    gl: gl::Shared,
    last_t: f32,
    ptr: Option<Pos2>,
    ptr_at: f32,
}

thread_local! {
    static STAGE: RefCell<Stage> = RefCell::new(Stage { views: HashMap::new(), birds: HashMap::new(), gl: Arc::new(Mutex::new(None)), last_t: 0.0, ptr: None, ptr_at: -9.0 });
    static PIN: RefCell<Option<Pose>> = const { RefCell::new(None) };
    static OFF: RefCell<bool> = const { RefCell::new(false) };
    /// A view to start from close on one room, then pull back (out of an
    /// agent's page to the house).
    static OUT_OF: RefCell<Option<(&'static str, usize)>> = const { RefCell::new(None) };
}

/// The next frame of view `key` starts close on room `room` and pulls back
/// to its own shot in about a third of a second.
pub fn come_out_of(key: &'static str, room: usize) {
    OUT_OF.with(|o| *o.borrow_mut() = Some((key, room)));
}

thread_local! {
    /// When the 3D house was last drawn (egui's clock).
    static DRAWN: std::cell::Cell<f64> = const { std::cell::Cell::new(-1.0) };
}

/// Call once a frame, after the UI: once the house has been off screen for
/// a few seconds, its big GPU buffers are let go.
pub fn tidy(ctx: &egui::Context) {
    if usable() {
        faces::make(ctx);
    }
    let now = ctx.input(|i| i.time);
    let last = DRAWN.with(|d| d.get());
    if last < 0.0 || now - last < 3.0 {
        return;
    }
    let shared = STAGE.with(|s| s.borrow().gl.clone());
    let holds = matches!(shared.lock().ok().as_deref(), Some(Some(Ok(r))) if r.holds_buffers());
    if !holds {
        return;
    }
    let cb = egui_glow::CallbackFn::new(move |_info, painter| {
        if let Ok(mut slot) = shared.lock() {
            if let Some(Ok(r)) = slot.as_mut() {
                r.release(painter.gl());
            }
        }
    });
    // a callback needs a place on screen to run: one pixel, drawing nothing
    let px = Rect::from_min_size(Pos2::ZERO, egui::vec2(1.0, 1.0));
    ctx.layer_painter(egui::LayerId::background()).add(egui::PaintCallback { rect: px, callback: Arc::new(cb) });
}

/// Is any of the window on screen? False while another window covers it
/// completely, or it's minimised or on another Space: then the house isn't
/// drawn at all.
pub fn window_visible() -> bool {
    // a picture is taken whether or not the window is covered (it opens
    // behind); only measuring a covered window asks the Mac
    static PICTURE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *PICTURE.get_or_init(|| std::env::args().any(|a| a.starts_with("--screenshot") || a == "-screenshot")) && (crate::perf::hold() == 0.0 || crate::perf::drawn()) {
        return true;
    }
    #[cfg(target_os = "macos")]
    {
        use objc2::runtime::AnyObject;
        use objc2::{class, msg_send};
        // SAFETY: NSApplication.sharedApplication exists once the app runs,
        // and occlusionState is a plain NSUInteger getter (bit 1: visible).
        unsafe {
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            if app.is_null() {
                return true;
            }
            let st: usize = msg_send![app, occlusionState];
            st & 2 != 0
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
}

/// Hold the chosen bird in one pose (for pictures).
pub fn pin_pose(p: Option<Pose>) {
    PIN.with(|c| *c.borrow_mut() = p);
}
pub fn pinned_pose() -> Option<Pose> {
    PIN.with(|c| *c.borrow())
}

thread_local! {
    static AGE: RefCell<Option<f32>> = const { RefCell::new(None) };
}
/// Hold the pinned pose at this age (seconds since it began).
pub fn pin_age(a: Option<f32>) {
    AGE.with(|c| *c.borrow_mut() = a);
}

/// Draw the house flat, as before (for pictures and comparisons).
pub fn set_off(off: bool) {
    OFF.with(|c| *c.borrow_mut() = off);
}

/// Can the 3D house be drawn here? False once the GL has said no, or when
/// switched off.
pub fn usable() -> bool {
    if OFF.with(|c| *c.borrow()) {
        return false;
    }
    STAGE.with(|s| !matches!(s.borrow().gl.lock().ok().as_deref(), Some(Some(Err(_)))))
}

/// Why the 3D house isn't drawn, if the GL said no.
pub fn why_not() -> Option<String> {
    STAGE.with(|s| match s.borrow().gl.lock().ok().as_deref() {
        Some(Some(Err(e))) => Some(e.clone()),
        _ => None,
    })
}

thread_local! {
    static CPU: RefCell<(f32, u32)> = const { RefCell::new((0.0, 0)) };
}

/// Keep a running average of the scene's CPU time per frame.
pub fn note_cpu(ms: f32) {
    CPU.with(|c| {
        let mut c = c.borrow_mut();
        c.0 = if c.1 == 0 { ms } else { c.0 * 0.95 + ms * 0.05 };
        c.1 += 1;
    });
}
pub fn cpu_ms() -> (f32, u32) {
    CPU.with(|c| *c.borrow())
}

/// The GPU time of the last frame, in milliseconds (0 until measured).
pub fn gpu_ms() -> f32 {
    STAGE.with(|s| match s.borrow().gl.lock().ok().as_deref() {
        Some(Some(Ok(r))) => r.gpu_ms,
        _ => 0.0,
    })
}

const BIRD_SCALE: f32 = 1.24;

/// The furniture of an inside view, leaving out any piece the view would
/// cut in half at its edges.
fn inside_frame(house: &world::House, cam: &(V3, V3), aspect: f32, who: Option<&Who>) -> scene::Frame {
    let mut md = house.model.clone();
    for (p, show) in house.pieces.iter().zip(shown_pieces(house, cam, aspect, who)) {
        for n in &p.nodes {
            md.nodes[*n].visible = show;
        }
    }
    let mut f = scene::Frame::default();
    f.add(&md, &M4::IDENTITY);
    f
}

/// Which pieces of furniture an inside view shows: each whole in view, and
/// no small thing on the wall half behind the bird's head (that reads as a
/// mistake; a bookcase behind the bird is fine).
fn shown_pieces(house: &world::House, cam: &(V3, V3), aspect: f32, who: Option<&Who>) -> Vec<bool> {
    let behind = head_box(house, cam, aspect, who);
    house
        .pieces
        .iter()
        .map(|p| {
            let hidden = on_wall(p) && behind.is_some_and(|b| b.intersects(screen_box(p.lo, p.hi, cam, aspect)));
            piece_fits(p, cam, aspect) && !hidden
        })
        .collect()
}

/// A small thing hung on the back wall (a window, a picture, a pegboard).
fn on_wall(p: &world::Piece) -> bool {
    p.lo.z < -RD / 2.0 + 0.25 && p.hi.y - p.lo.y < 1.2 && p.lo.y > 0.25
}

/// A box's outline in the view, in -1..1 units.
fn screen_box(lo: V3, hi: V3, cam: &(V3, V3), aspect: f32) -> Rect {
    let vp = M4::perspective(28.0, aspect, 0.1, 80.0).mul(&M4::look_at(cam.0, cam.1, v3(0.0, 1.0, 0.0)));
    let mut r = Rect::NOTHING;
    for k in 0..8 {
        let c = v3(if k & 1 == 0 { lo.x } else { hi.x }, if k & 2 == 0 { lo.y } else { hi.y }, if k & 4 == 0 { lo.z } else { hi.z });
        let q = vp.project(c);
        r.extend_with(egui::pos2(q.x, q.y));
    }
    r
}

/// Where the bird's head (crest, ears, glasses) is in an inside view.
fn head_box(house: &world::House, cam: &(V3, V3), aspect: f32, who: Option<&Who>) -> Option<Rect> {
    let w = who?;
    let r = house.rooms.first()?;
    let home = home_of(r);
    let top = match w.look.kind {
        crate::birds::Kind::Heron => 1.62,
        crate::birds::Kind::Kiwi => 1.2,
        _ => 1.4,
    } * BIRD_SCALE;
    // wide enough for a heron's beak and an owl's ears
    Some(screen_box(home + v3(-0.75, top - 0.85, 0.0), home + v3(0.8, top + 0.15, 0.0), cam, aspect).expand(0.03))
}

/// Whether a piece of furniture is whole in an inside view.
fn piece_fits(p: &world::Piece, cam: &(V3, V3), aspect: f32) -> bool {
    let tn = (28.0f32.to_radians() * 0.5).tan();
    let (eye, at) = *cam;
    let depth = (eye.z - p.front).max(0.1);
    let half = depth * tn * aspect;
    let cx = eye.x + (at.x - eye.x) * (eye.z - p.front) / (eye.z - at.z).max(0.1);
    // a piece against a side wall ends at the wall
    let inner = RW / 2.0 - 0.07;
    p.left.max(-inner) > cx - half + 0.02 && p.right.min(inner) < cx + half - 0.02
}

fn home_of(r: &world::RoomAt) -> V3 {
    v3(r.x - 0.40, r.y + 0.02, 0.85)
}

/// How much of the room either side of the bird an inside view keeps:
/// the bird and its tray, with a little air.
const INSIDE_HALF_W: f32 = 1.2;

/// The camera for a shot: where it stands and what it looks at.
fn aim(shot: Shot, house: &world::House, aspect: f32, mx: f32, my: f32, who: &[Who], birds: &HashMap<u64, Slot>) -> (V3, V3) {
    let tn = (28.0f32.to_radians() * 0.5).tan();
    match shot {
        Shot::House { scroll } => {
            let d = (5.15 / tn).max(5.35 / (tn * aspect));
            // three floors and the roof fill the view; more floors scroll
            let top = house.floors as f32 * RH;
            let y = top - 2.55 - scroll * RH;
            (v3(mx * 1.5, y + my * 0.9, d + 0.6), v3(0.0, y, 0.0))
        }
        Shot::Room(i) => {
            let r = house.rooms.get(i).copied().unwrap_or(world::room_at(0, 1));
            let w = who.iter().find(|w| w.room == i);
            let hr = if w.map(|w| w.look.kind) == Some(crate::birds::Kind::Heron) { 0.1 } else { 0.0 };
            let up = w.and_then(|w| birds.get(&w.id)).map_or(0.0, |s| if s.bird.act == Pose::Yay { 1.0 } else { 0.0 });
            let d = (1.18 / tn).max(1.08 / (tn * aspect.min(1.2))) + up * 2.2;
            (v3(r.x + mx * 0.55, r.y + 1.0 + my * 0.25 + hr, RD / 2.0 + d), v3(r.x - 0.05, r.y + 0.90 + hr + up * 0.38, 0.0))
        }
        Shot::Sites { gap } => {
            // every house whole: its ladders either side, the flag above
            let n = (house.rooms.len() / site::ROOMS).max(1) as f32;
            let hw = ((n - 1.0) * gap / 2.0 + world::HW / 2.0 + 1.4).max(n * gap / 2.0);
            let (lo, hi) = (-1.1, site::TOP + 3.3);
            let hv = ((hi - lo) / 2.0).max(hw / aspect.max(0.1));
            let d = hv / tn + RD / 2.0;
            // a tall view keeps the house a little above its middle
            let cy = (lo + hi) / 2.0 - (hv - (hi - lo) / 2.0) * 0.12;
            (v3(mx * 1.2, cy + 0.6 + my * 0.5, d), v3(0.0, cy, 0.0))
        }
        Shot::Solo { fill } => {
            // the bird stands about 1.25 tall, its feet at the bottom
            let h = 1.25 * BIRD_SCALE / fill.max(0.05);
            let d = h / 2.0 / tn;
            let _ = (aspect, mx, my);
            (v3(0.0, h / 2.0 - 0.05, d), v3(0.0, h / 2.0 - 0.05, 0.0))
        }
        Shot::Inside => {
            let r = house.rooms.first().copied().unwrap_or(world::room_at(0, 1));
            let home = home_of(&r);
            let w = who.first();
            let tall = match w.map(|w| w.look.kind) {
                Some(crate::birds::Kind::Heron) => 1.62,
                Some(crate::birds::Kind::Kiwi) => 1.2,
                _ => 1.4,
            } * BIRD_SCALE
                + 0.15;
            let up = w.and_then(|w| birds.get(&w.id)).map_or(0.0, |s| if s.bird.act == Pose::Yay { 1.0 } else { 0.0 });
            // crest to feet with air above and below
            let hv_bird = (tall + 0.3) / 2.0 * 1.1 + up * 0.45;
            let aspect = aspect.max(0.1);
            // the bird with air either side, and its furniture when the
            // shape allows: the view widens for it, up to a point
            let inner = RW / 2.0 - 0.07;
            let reach = house.pieces.iter().map(|p| p.right.min(inner)).fold(home.x + INSIDE_HALF_W, f32::max);
            let (left, right) = (home.x - 0.85, reach);
            let want = (right - left) / 2.0 + 0.05;
            let hv = hv_bird.max(INSIDE_HALF_W / aspect).max((want / aspect).min(hv_bird * 1.65));
            // centred on bird and furniture, but never so far the bird leaves
            let half = hv * aspect;
            let slack = (half - 0.85).max(0.0);
            let cx = ((left + right) / 2.0).clamp(home.x - slack, home.x + slack);
            let d = hv / tn;
            let cy = r.y + (tall - 0.15) / 2.0 + up * 0.35;
            (v3(cx + mx * 0.12, cy + my * 0.06, home.z + d), v3(cx, cy, home.z))
        }
        Shot::Table => {
            // the whole row in view, feet at the bottom edge, a little from above
            let n = who.len();
            let tall: f32 = if n > 5 { 2.35 } else { 1.75 };
            // a few birds stand the size a full table would give them, not bigger
            let wide = (table_width(n) + 0.8).max(5.4);
            // half the view's height: whichever of the row's height or width
            // decides, with the feet kept on the bottom edge
            let hv = (tall / 2.0).max(wide / 2.0 / aspect.max(0.1));
            let d = hv / tn;
            let cy = hv - 0.1;
            let _ = (mx, my);
            (v3(0.0, cy + 0.25, d), v3(0.0, cy, -0.2))
        }
    }
}

/// Draw the scene into `rect` and say where things are on screen.
pub fn show(ui: &mut egui::Ui, rect: Rect, clip: Rect, input: &In) -> Out {
    let started = std::time::Instant::now();
    let mut out = Out::default();
    STAGE.with(|st| {
        let mut st = st.borrow_mut();
        let st = &mut *st;
        let mut vw = st.views.remove(input.key).unwrap_or_default();
        let inside = input.shot == Shot::Inside;
        let sites = !input.sites.is_empty();
        if let Shot::Sites { gap } = input.shot {
            if vw.house.is_none() || vw.sites.0 != input.sites || vw.sites.1 != gap || vw.sites.2 != input.season.snow {
                vw.house = Some(site::build(input.sites, gap, input.season.snow));
                vw.sites = (input.sites.to_vec(), gap, input.season.snow);
            }
        } else if vw.house.is_none() || vw.rooms != input.rooms {
            vw.house = Some(match input.rooms.first() {
                Some(r) if inside => world::build_inside(r),
                _ => world::build_house(input.rooms),
            });
            vw.rooms = input.rooms.to_vec();
        }
        let house = vw.house.as_ref().unwrap();
        let aspect = rect.width() / rect.height().max(1.0);
        let ndc = |p: Pos2| v3((p.x - rect.left()) / rect.width() * 2.0 - 1.0, -((p.y - rect.top()) / rect.height() * 2.0 - 1.0), 0.0);
        let (mx, my) = match input.pointer.filter(|p| rect.contains(*p)) {
            Some(p) if !input.still => {
                let n = ndc(p);
                (n.x, n.y)
            }
            _ => (0.0, 0.0),
        };
        // the camera eases toward its shot (cuts under Calm)
        let goal = aim(input.shot, house, aspect, mx, my, input.who, &st.birds);
        if let Some((_, room)) = OUT_OF.with(|o| o.borrow_mut().take_if(|(k, _)| *k == input.key)) {
            if !input.still && room < house.rooms.len() {
                vw.cam = Some(aim(Shot::Room(room), house, aspect, 0.0, 0.0, input.who, &st.birds));
                vw.fast_until = input.t + 0.6;
            }
        }
        // out of a room it settles in about 350 ms; otherwise more gently
        let rate = if input.t < vw.fast_until { 11.0 } else { 4.6 };
        // a street in a window being resized follows at once, always whole
        let resized = sites && (vw.shape - aspect).abs() > 0.001;
        vw.shape = aspect;
        let k = if input.still || resized || vw.cam.is_none() { 1.0 } else { 1.0 - (-input.dt * rate).exp() };
        let (cp, ct) = vw.cam.unwrap_or(goal);
        let cam = (cp.lerp(goal.0, k), ct.lerp(goal.1, k));
        vw.cam = Some(cam);
        let view = M4::look_at(cam.0, cam.1, v3(0.0, 1.0, 0.0));
        let proj = M4::perspective(28.0, aspect, 0.1, 80.0);
        let vp = proj.mul(&view);
        let to_screen = |p: V3| {
            let q = vp.project(p);
            egui::pos2(rect.left() + (q.x + 1.0) * 0.5 * rect.width(), rect.top() + (1.0 - q.y) * 0.5 * rect.height())
        };
        // the birds
        // a bird no view has drawn for a few seconds is let go (two views can
        // show the same bird in one frame: the house and the card visit)
        st.birds.retain(|id, s| input.who.iter().any(|w| w.id == *id) || input.t - s.seen < 5.0 || input.t < s.seen);
        let table = input.shot == Shot::Table;
        let speaker_x = if table { input.who.iter().position(|w| w.pose == Pose::Talk).map(|i| table_spot(i, input.who.len()).x) } else { None };
        let solo = matches!(input.shot, Shot::Solo { .. }) || table;
        let mut frame = if solo {
            scene::Frame::default()
        } else if inside {
            inside_frame(house, &cam, aspect, input.who.first())
        } else {
            house.frame.clone()
        };
        let pinned = pinned_pose();
        if input.pointer != st.ptr {
            st.ptr = input.pointer;
            st.ptr_at = input.t;
        }
        let fresh = input.t - st.ptr_at < 4.0;
        for (wi, w) in input.who.iter().enumerate() {
            let slot = st.birds.entry(w.id).or_insert_with(|| Slot { bird: Bird::new(w.look, (w.id % 97) as f32 * 0.37), hovered: false, seen: input.t });
            slot.seen = input.t;
            if slot.bird.look != w.look {
                slot.bird = Bird::new(w.look, (w.id % 97) as f32 * 0.37);
            }
            // an away bird keeps its place in the list (empty), so every
            // other bird's rectangle stays at its own `who` index
            if w.away {
                out.birds.push(Rect::NOTHING);
                continue;
            }
            let focus = input.shot == Shot::Room(w.room) || inside || (solo && !table);
            let pose = match (pinned, focus) {
                (Some(p), true) => p,
                _ => w.pose,
            };
            slot.bird.set(pose, input.t);
            if let (true, Some(age)) = (focus && pinned.is_some(), AGE.with(|c| *c.borrow())) {
                slot.bird.t0 = input.t - age;
            }
            let home = if table {
                table_spot(wi, input.who.len())
            } else if solo {
                V3::default()
            } else {
                let Some(ra) = house.rooms.get(w.room) else {
                    out.birds.push(Rect::NOTHING);
                    continue;
                };
                home_of(ra)
            };
            // at the table, listeners turn to whoever is talking
            // writing blind, it turns its back so as not to see the others' pages
            let yaw = match speaker_x {
                _ if w.blind => if wi % 2 == 0 { 2.5 } else { -2.5 },
                Some(sx) if w.pose != Pose::Talk => clamp((sx - home.x) * 0.9, -0.75, 0.75),
                _ => 0.0,
            };
            let base = M4::trs(home, v3(0.0, yaw, 0.0), v3(BIRD_SCALE, BIRD_SCALE, BIRD_SCALE));
            // where it's seen, and whether the pointer is near enough to look at
            let head = to_screen(home + v3(0.0, 1.1 * BIRD_SCALE, 0.3));
            let feet = to_screen(home);
            let span = (feet.y - head.y).abs().max(8.0) * 1.25;
            let brect = Rect::from_center_size(egui::pos2((head.x + feet.x) / 2.0, (head.y + feet.y) / 2.0 - span * 0.05), egui::vec2(span * 0.85, span * 1.15));
            out.birds.push(brect);
            let mut gaze = None;
            if let Some(p) = input.pointer.filter(|p| rect.contains(*p) && fresh && !input.still) {
                let n = ndc(p);
                let hv = vp.project(home + v3(0.0, 1.1 * BIRD_SCALE, 0.3));
                let dx = (n.x - hv.x) * aspect;
                let dy = n.y - hv.y;
                let ds = (dx * dx + dy * dy).sqrt();
                let over = brect.contains(p);
                if slot.bird.act == Pose::Ask {
                    gaze = Some(Gaze { x: clamp(dx * 1.2, -0.8, 0.8), y: clamp(dy, -0.6, 0.6), k: 0.85 });
                } else if over || focus || ds < 0.32 {
                    let kk = if over || focus { 0.92 } else { 0.7 };
                    gaze = Some(Gaze { x: clamp(dx * if focus { 1.1 } else { 2.2 }, -1.2, 1.2), y: clamp(dy * if focus { 1.0 } else { 2.0 }, -1.0, 1.0), k: kk });
                }
                if over && !slot.hovered && !focus {
                    slot.bird.s[0].v += 1.5;
                }
                slot.hovered = over;
                if over && input.clicked.is_some_and(|c| brect.contains(c)) {
                    slot.bird.poke = 0.75;
                }
            } else {
                slot.hovered = false;
            }
            if w.blind {
                gaze = Some(Gaze { x: 0.0, y: -0.5, k: 0.9 });
            }
            if gaze.is_none() && table && slot.bird.act != Pose::Talk {
                // listening: eyes on the speaker
                if let Some(sx) = speaker_x {
                    gaze = Some(Gaze { x: clamp((sx - home.x) * 0.8, -1.0, 1.0), y: 0.05, k: 0.8 });
                }
            }
            if gaze.is_none() && slot.bird.act == Pose::Talk {
                gaze = Some(Gaze { x: 0.0, y: 0.0, k: 0.8 });
            }
            if focus && !solo {
                if let Some(ra) = house.rooms.get(w.room) {
                    // inside, the room's things go where nothing else is:
                    // not over furniture, not behind the bird, not off the view
                    let mut avoid: Vec<Rect> = Vec::new();
                    if inside {
                        avoid.push(brect.shrink2(egui::vec2(brect.width() * 0.08, 0.0)));
                        for p in house.pieces.iter().filter(|p| piece_fits(p, &cam, aspect)) {
                            let mut r = Rect::NOTHING;
                            for k in 0..8 {
                                let c = v3(if k & 1 == 0 { p.lo.x } else { p.hi.x }, if k & 2 == 0 { p.lo.y } else { p.hi.y }, if k & 4 == 0 { p.lo.z } else { p.hi.z });
                                r.extend_with(to_screen(c));
                            }
                            avoid.push(r);
                        }
                    }
                    let place = Place { inside, avoid, view: rect.shrink(6.0) };
                    things(&mut frame, &mut out.things, ra, w, &to_screen, input.eve, place);
                }
            }
            slot.bird.leap = if focus { 1.7 } else { 4.2 };
            slot.bird.gentle = input.gentle;
            slot.bird.tick(input.dt.min(0.1), input.t, gaze, input.still);
            frame.add(&slot.bird.model, &base);
            let _ = wi;
        }
        // rooms on screen and their name plates
        for r in house.rooms.iter().filter(|_| !solo && !inside) {
            let a = to_screen(v3(r.x - RW / 2.0, r.y + RH - 0.07, RD / 2.0));
            let b = to_screen(v3(r.x + RW / 2.0, r.y, RD / 2.0));
            out.rooms.push(Rect::from_two_pos(a, b));
            let p = to_screen(v3(r.x - RW / 2.0 + 0.12, r.y + RH - 0.21, RD / 2.0 - 0.12));
            let q = to_screen(v3(r.x - RW / 2.0 + 0.12, r.y + RH - 0.47, RD / 2.0 - 0.12));
            out.plates.push((p, (q.y - p.y).abs()));
            if sites {
                let front = RD / 2.0 + 0.07;
                out.bands.push(Rect::from_two_pos(to_screen(v3(r.x - RW / 2.0, r.y, front)), to_screen(v3(r.x + RW / 2.0, r.y - site::BAND, front))));
            }
        }
        // light: the lamps of lived-in rooms come on in the evening
        let homes: Vec<bool> = if sites { input.sites.iter().flat_map(|s| s.rooms.iter().map(|r| r.is_some())).collect() } else { vw.rooms.iter().map(|r| r.lived).collect() };
        let lamps: Vec<V3> = house.rooms.iter().zip(homes).filter(|(_, lived)| *lived && !solo).map(|(r, _)| v3(r.x + 0.7, r.y + 1.85, 1.45)).collect();
        let (shadow_to, half) = match input.shot {
            Shot::Room(i) => {
                let r = house.rooms.get(i).copied().unwrap_or(world::room_at(0, 1));
                (v3(r.x, r.y + 1.0, 0.0), 3.2)
            }
            Shot::Inside => {
                let r = house.rooms.first().copied().unwrap_or(world::room_at(0, 1));
                (v3(r.x, r.y + 1.0, 0.0), 3.2)
            }
            Shot::House { .. } => (v3(0.0, cam.1.y - 0.5, 0.0), 9.5),
            Shot::Sites { gap } => (v3(0.0, 3.4, 0.0), 8.0 + (input.sites.len().max(1) - 1) as f32 * gap / 2.0),
            Shot::Solo { .. } => (v3(0.0, 0.7, 0.0), 1.6),
            Shot::Table => (v3(0.0, 0.8, -0.4), (table_width(input.who.len()) / 2.0 + 1.2).max(1.8)),
        };
        let mut light = world::light(input.eve, &lamps, shadow_to, half);
        if light.points.len() > 12 {
            // only the nearest lamps light the view
            light.points.sort_by(|a, b| (a.0 - cam.1).len().partial_cmp(&(b.0 - cam.1).len()).unwrap());
            light.points.truncate(12);
        }
        if sites {
            season_light(&mut light, input.season);
        } else if !solo && !inside {
            // close on one room, the roof's lights would hang across the top
            let mut sn = input.season;
            if matches!(input.shot, Shot::Room(_)) {
                sn.lights = false;
            }
            season(&mut frame, house, sn, input.eve, input.t);
            season_light(&mut light, input.season);
        }
        // the roof's round windows glow in the evening
        for (w, m) in house.attic_at.iter().filter(|_| !solo) {
            let mut m = *m;
            m.emi = math::lin(0xffd070) * (input.eve * 1.3);
            frame.push(scene::TUBE, w, &m, true);
        }
        let shadow_size = if matches!(input.shot, Shot::Room(_) | Shot::Inside) { 1024 } else { 1536 };
        let packet = Arc::new(gl::Packet { frame, view, proj, cam: cam.0, light, shadow_size });
        let shared = st.gl.clone();
        let cb = egui_glow::CallbackFn::new(move |info, painter| {
            let gl = painter.gl();
            let Ok(mut slot) = shared.lock() else { return };
            if slot.is_none() {
                *slot = Some(gl::Renderer::new(gl));
                if let Some(Err(e)) = slot.as_ref() {
                    eprintln!("3D house off: {e}");
                }
            }
            let Some(Ok(r)) = slot.as_mut() else { return };
            let v = info.viewport_in_pixels();
            let c = info.clip_rect_in_pixels();
            if let Err(e) = r.paint(gl, &packet, v.left_px, v.from_bottom_px, v.width_px, v.height_px, (c.left_px, c.from_bottom_px, c.width_px, c.height_px)) {
                eprintln!("3D house off: {e}");
                r.drop_gl(gl);
                *slot = Some(Err(e));
                unsafe {
                    use eframe::glow::HasContext;
                    gl.bind_framebuffer(eframe::glow::FRAMEBUFFER, None);
                }
            }
        });
        if window_visible() {
            ui.painter_at(clip).add(egui::PaintCallback { rect, callback: Arc::new(cb) });
        }
        DRAWN.with(|d| d.set(ui.input(|i| i.time)));
        out.lively = !input.still;
        st.last_t = input.t;
        st.views.insert(input.key, vw);
    });
    out.cpu_ms = started.elapsed().as_secs_f32() * 1000.0;
    out
}

/// Snow on the roof ridge and the garden in winter; in December a string
/// of lights along the eaves, brighter in the evening.
fn season(frame: &mut scene::Frame, house: &world::House, s: crate::daylight::Season, eve: f32, t: f32) {
    use scene::Mat;
    let hh = house.top - 1.83;
    if s.snow {
        let white = Mat::of(0xf6f9ff, 0.9);
        let ridge = world::HW - 3.0 + 0.1;
        // soft lumps of snow along the ridge, sitting into the tiles
        let n = 14;
        for k in 0..n {
            let x = -ridge / 2.0 + ridge * (k as f32 + 0.5) / n as f32;
            let r = 0.2 + 0.05 * ((k * 5) % 3) as f32;
            frame.push(scene::SPHERE, &M4::trs(v3(x, hh + 1.79 + 0.05, 0.0), V3::default(), v3(r * 1.3, 0.15, (RD + 0.4) / 2.0)), &white, true);
        }
        frame.push(scene::BOX, &M4::trs(v3(0.0, hh + 0.1, RD / 2.0 + 0.36), V3::default(), v3(world::HW + 1.0, 0.07, 0.16)), &white, true);
        frame.push(scene::BOX, &M4::trs(v3(0.0, -0.06, 0.0), V3::default(), v3(17.5, 0.02, 12.0)), &white, false);
    }
    // the garden's bushes, where world::build puts them
    let bushes: Vec<(f32, f32, f32)> = (0..14)
        .map(|i| {
            let side = if i % 2 == 1 { 1.0 } else { -1.0 };
            let x = side * (world::HW / 2.0 + 0.5 + (i % 7) as f32 * 0.36);
            let z = 0.4 + ((i * 37) % 10) as f32 / 6.0;
            (x, 0.02 + 0.1 * (i % 3) as f32, z)
        })
        .collect();
    let ball = |f: &mut scene::Frame, p: V3, r: V3, m: &Mat| f.push(scene::SPHERE, &M4::trs(p, V3::default(), r), m, true);
    if s.blossom {
        // pink and white blossom over every bush, and flowers in the grass
        let pinks = [Mat::of(0xffb3cf, 0.6), Mat::of(0xfff0f5, 0.6), Mat::of(0xff8fb8, 0.6)];
        for (i, (x, y, z)) in bushes.iter().enumerate() {
            for k in 0..5 {
                let a = k as f32 * 1.26 + i as f32;
                ball(frame, v3(x + a.cos() * 0.22, y + 0.28 + (k % 2) as f32 * 0.08, z + a.sin() * 0.18 + 0.08), v3(0.075, 0.07, 0.075), &pinks[(i + k) % 3]);
            }
        }
        let tulips = [0xff5a6e, 0xffd447, 0xb68cff, 0xffffff];
        for k in 0..36 {
            let side = if k % 2 == 0 { 1.0 } else { -1.0 };
            let x = side * (world::HW / 2.0 + 0.3 + ((k * 13) % 17) as f32 * 0.17);
            let z = 1.2 + ((k * 7) % 11) as f32 * 0.17;
            frame.push(scene::BOX, &M4::trs(v3(x, 0.07, z), V3::default(), v3(0.015, 0.14, 0.015)), &Mat::of(0x3f8f3a, 0.9), false);
            ball(frame, v3(x, 0.16, z), v3(0.045, 0.055, 0.045), &Mat::of(tulips[k % 4], 0.55));
        }
    }
    if s.summer {
        // sunflowers along both walls, the grass a deeper green
        for k in 0..10 {
            let side = if k % 2 == 0 { 1.0 } else { -1.0 };
            let x = side * (world::HW / 2.0 + 0.25 + (k / 2) as f32 * 0.16);
            let z = -0.6 + (k / 2) as f32 * 0.22;
            let h = 1.0 + (k % 3) as f32 * 0.25;
            frame.push(scene::BOX, &M4::trs(v3(x, h / 2.0, z), V3::default(), v3(0.03, h, 0.03)), &Mat::of(0x4f8f2f, 0.9), true);
            ball(frame, v3(x, h, z + 0.05), v3(0.16, 0.16, 0.05), &Mat::of(0xffc21a, 0.6));
            ball(frame, v3(x, h, z + 0.09), v3(0.07, 0.07, 0.03), &Mat::of(0x6b3b17, 0.8));
        }
        for (i, (x, y, z)) in bushes.iter().enumerate() {
            ball(frame, v3(*x, y + 0.02, *z), v3(0.38, 0.36 + 0.03 * (i % 3) as f32, 0.33), &Mat::of(0x2f8f3a, 1.0));
        }
    }
    if s.autumn {
        // the bushes turned, and leaves fallen on the grass
        let leaves = [0xe8742a, 0xc9452a, 0xf0b43a, 0xa85a2a];
        for (i, (x, y, z)) in bushes.iter().enumerate() {
            ball(frame, v3(*x, y + 0.02, *z), v3(0.37, 0.35 + 0.03 * (i % 3) as f32, 0.33), &Mat::of(leaves[i % 4], 0.9));
        }
        for k in 0..70 {
            let side = if k % 2 == 0 { 1.0 } else { -1.0 };
            let x = side * (0.6 + ((k * 29) % 41) as f32 * 0.16);
            let z = 0.9 + ((k * 17) % 23) as f32 * 0.1;
            let a = k as f32 * 0.7;
            frame.push(scene::BOX, &M4::trs(v3(x, 0.0, z), v3(0.0, a, 0.0), v3(0.12, 0.012, 0.07)), &Mat::of(leaves[k % 4], 0.9), false);
        }
    }
    if s.lights {
        let cols = [0xff5a4e, 0xffd24a, 0x4fc3ff, 0x7be07b];
        let n = 28;
        for k in 0..n {
            let x = -world::HW / 2.0 - 0.5 + (world::HW + 1.0) * k as f32 / (n - 1) as f32;
            let sag = ((k % 4) as f32 - 1.5).abs() * 0.03;
            let c = cols[k % 4];
            let tw = 0.75 + 0.25 * ((t * 1.7 + k as f32 * 1.3).sin() * 0.5 + 0.5);
            let m = Mat::of(c, 0.4).glow(c, (0.5 + eve * 1.6) * tw);
            frame.push(scene::SPHERE, &M4::trs(v3(x, hh + 0.0 - sag, RD / 2.0 + 0.42), V3::default(), v3(0.055, 0.075, 0.055)), &m, false);
        }
    }
}

/// The light by season: a high bright summer sun, a low gold autumn one,
/// a fresh spring sky, a pale winter. Small changes: the house stays itself.
fn season_light(l: &mut gl::Light, s: crate::daylight::Season) {
    let tint = |v: V3, c: u32, k: f32| {
        let t = crate::alive::math::lin(c);
        v3(v.x * (1.0 - k + k * t.x), v.y * (1.0 - k + k * t.y), v.z * (1.0 - k + k * t.z))
    };
    if s.summer {
        l.sun = tint(l.sun, 0xfff4c0, 0.5) * 1.18;
        l.sky = l.sky * 1.06;
    } else if s.autumn {
        l.sun = tint(l.sun, 0xffb86a, 0.55) * 1.05;
        l.ground = tint(l.ground, 0xd98a4a, 0.4);
        l.sky = tint(l.sky, 0xffe2c2, 0.3) * 0.95;
    } else if s.blossom {
        l.sky = tint(l.sky, 0xf2f8ff, 0.4) * 1.04;
        l.ground = tint(l.ground, 0xf8d6e2, 0.3);
    } else if s.snow {
        l.sun = tint(l.sun, 0xe6f0ff, 0.45) * 0.92;
        l.ground = tint(l.ground, 0xeef4ff, 0.5) * 1.1;
    }
}

/// The shelf of finished jobs, the result tray and the browser window, in
/// the room in view; each says where it is on screen, to be clicked.
/// Where the room's own things may go: anywhere in the house view; inside
/// one room, only where they cover nothing and are whole in view.
struct Place {
    inside: bool,
    avoid: Vec<Rect>,
    view: Rect,
}

impl Place {
    /// The first spot whose screen box is free, and mark it taken.
    fn pick(&mut self, spots: &[(f32, f32, f32)], at: &dyn Fn(f32, f32, f32) -> Rect) -> Option<(f32, f32, f32)> {
        if !self.inside {
            return spots.first().copied();
        }
        let s = spots.iter().copied().find(|&(x, y, z)| {
            let r = at(x, y, z);
            self.view.contains_rect(r) && !self.avoid.iter().any(|a| a.intersects(r))
        })?;
        self.avoid.push(at(s.0, s.1, s.2));
        Some(s)
    }
}

fn things(frame: &mut scene::Frame, hits: &mut Vec<(&'static str, Rect)>, r: &world::RoomAt, w: &Who, to_screen: &dyn Fn(V3) -> Pos2, eve: f32, mut place: Place) {
    use scene::{Mat, BOX};
    let inside = place.inside;
    let rect_of = |a: V3, b: V3| {
        let (p, q) = (to_screen(a), to_screen(b));
        Rect::from_two_pos(p, q).expand(6.0)
    };
    let cube = |f: &mut scene::Frame, p: V3, s: V3, m: Mat| f.push(BOX, &M4::trs(p, V3::default(), s), &m, true);
    let shelf_box = |x0: f32, y: f32, z: f32| rect_of(v3(x0 - 0.04, y + 0.3, z + 0.13), v3(x0 + 0.9, y - 0.05, z + 0.13));
    let shelf_spots: Vec<(f32, f32, f32)> = [1.62f32, 1.3, 0.95]
        .iter()
        .flat_map(|&y| (0..12).map(move |k| (r.x - RW / 2.0 + 0.2 + k as f32 * 0.2, r.y + y, -RD / 2.0 + 0.32)))
        .filter(|s| s.0 + 0.94 < r.x + RW / 2.0 - 0.07)
        .collect();
    let shelf_at = if w.shelf > 0 { place.pick(&shelf_spots, &shelf_box) } else { None };
    if let Some((x0, y, z)) = shelf_at {
        // a board on the wall, a jar for every finished job
        cube(frame, v3(x0 + 0.42, y, z), v3(0.9, 0.04, 0.26), Mat::of(0xa0673d, 0.7));
        let jars = [0x2fa58f, 0xffc93c, 0xff8a78, 0x5aa7ec, 0xc3a4f0, 0x9ccc52];
        for k in 0..w.shelf.min(6) {
            let h = 0.16 + (k % 3) as f32 * 0.03;
            cube(frame, v3(x0 + 0.1 + k as f32 * 0.14, y + 0.02 + h / 2.0, z), v3(0.1, h, 0.1), Mat::of(jars[k as usize % 6], 0.45));
        }
        hits.push(("shelf", shelf_box(x0, y, z)));
    }
    let tray_box = |x: f32, y: f32, z: f32| rect_of(v3(x - 0.26, y + 0.16, z + 0.16), v3(x + 0.26, y - 0.04, z + 0.16));
    let tray_spots: Vec<(f32, f32, f32)> = if inside {
        [0.5f32, 0.75, 1.0, -1.25, 0.3].iter().map(|dx| (r.x + dx, r.y + 0.03, 1.2)).collect()
    } else {
        vec![(r.x + 0.95, r.y + 0.03, 0.62)]
    };
    let tray_at = if w.tray { place.pick(&tray_spots, &tray_box) } else { None };
    if let Some((x, y, z)) = tray_at {
        // a tray at the front with the latest result on it
        cube(frame, v3(x, y, z), v3(0.46, 0.06, 0.32), Mat::of(0xc9884e, 0.6));
        cube(frame, v3(x - 0.02, y + 0.045, z), v3(0.32, 0.02, 0.22), Mat::of(0xfffaf0, 0.8));
        cube(frame, v3(x + 0.04, y + 0.065, z + 0.02), v3(0.3, 0.02, 0.2), Mat::of(0xffffff, 0.8));
        hits.push(("tray", tray_box(x, y, z)));
    }
    let web_box = |x: f32, y: f32, z: f32| rect_of(v3(x - 0.4, y + 0.3, z), v3(x + 0.4, y - 0.3, z));
    let web_spots: Vec<(f32, f32, f32)> = [1.55f32, 1.25]
        .iter()
        .flat_map(|&y| [0.95f32, 0.7, 0.45, 0.2, -0.05, -0.3, -0.55, -0.8, -1.05].map(move |dx| (r.x + dx, r.y + y, -RD / 2.0 + 0.09)))
        .collect();
    let web_at = if w.web { place.pick(&web_spots, &web_box) } else { None };
    if let Some((x, y, z)) = web_at {
        // a window onto its browser, glowing on the back wall
        cube(frame, v3(x, y, z), v3(0.78, 0.56, 0.04), Mat::of(0x3a2a20, 0.6));
        let glow = 0.35 + 0.4 * eve;
        cube(frame, v3(x, y, z + 0.025), v3(0.7, 0.48, 0.02), Mat::of(0x9fd8ff, 0.3).glow(0x9fd8ff, glow));
        cube(frame, v3(x, y + 0.19, z + 0.04), v3(0.7, 0.07, 0.02), Mat::of(0xeaf2f8, 0.5));
        for k in 0..3 {
            cube(frame, v3(x - 0.18 + k as f32 * 0.04, y - 0.02 - k as f32 * 0.07, z + 0.04), v3(0.3 - k as f32 * 0.06, 0.03, 0.01), Mat::of(0x5a7180, 0.6));
        }
        hits.push(("window", web_box(x, y, z)));
    }
}

/// A bird's look from what an agent already stores: its kind from its seed,
/// its colours from its palette, its outfit as saved (or a guess from its
/// room), and a mood from its kind and job.
pub fn look_of(seed: u64, palette: usize, outfit: Option<&str>, place: usize, role: &str) -> Look {
    let kind = crate::birds::Kind::of(seed);
    let (c, d, b) = crate::birds::PLUMAGE[palette % crate::birds::PLUMAGE.len()];
    let outfit = outfit.and_then(Outfit::from_key).unwrap_or_else(|| outfit_for(place));
    Look { kind, c, d, b, outfit, mood: mood_of(kind, role) }
}

/// What a bird wears when nobody has chosen: something for its room's work.
pub fn outfit_for(place: usize) -> Outfit {
    [Outfit::Pencil, Outfit::Glasses, Outfit::Bow, Outfit::Hat, Outfit::Scarf, Outfit::Apron, Outfit::Band, Outfit::Cap, Outfit::Beret][place % 9]
}

/// Resting lids and their tilt: from the kind of bird, then its job (a
/// reviewer looks harder to please, a helper kinder).
pub fn mood_of(kind: crate::birds::Kind, role: &str) -> [f32; 2] {
    use crate::birds::Kind::*;
    let mut m = match kind {
        Rook => [0.05, 0.0],
        Crest => [0.08, 0.1],
        Owl => [0.22, 0.08],
        Chick => [-0.08, -0.1],
        Puffin => [0.1, 0.0],
        Heron => [0.38, -0.12],
        Parrot => [0.18, 0.1],
        Kiwi => [0.15, -0.05],
    };
    let r = role.to_lowercase();
    if ["review", "check", "audit", "test", "qa"].iter().any(|w| r.contains(w)) {
        m[0] += 0.16;
        m[1] += 0.1;
    } else if ["help", "assist", "support", "care"].iter().any(|w| r.contains(w)) {
        m[1] -= 0.08;
    }
    [clamp(m[0], -0.12, 0.5), clamp(m[1], -0.25, 0.25)]
}

/// The pose that shows what an agent is doing right now.
pub fn pose_of(act: crate::birds::Act, doing: Option<crate::activity::Doing>, moment: Option<crate::activity::Moment>, paused: bool, eve: f32) -> Pose {
    use crate::activity::{Doing, Moment};
    use crate::birds::Act;
    if let Some(m) = moment {
        return if m == Moment::Done { Pose::Yay } else { Pose::Sad };
    }
    if paused {
        return Pose::Sleep;
    }
    match act {
        Act::Ask => Pose::Ask,
        Act::Talk => Pose::Talk,
        Act::Think => Pose::Think,
        Act::Rest => {
            if eve > 0.5 {
                Pose::Sleep
            } else {
                Pose::Tea
            }
        }
        Act::Idle => Pose::Tea,
        Act::Work => match doing {
            Some(Doing::Read) | Some(Doing::Web) => Pose::Read,
            Some(Doing::Run) => Pose::Build,
            Some(Doing::Think) | Some(Doing::Wait) => Pose::Think,
            Some(Doing::Speak) => Pose::Talk,
            _ => Pose::Work,
        },
    }
}

/// The words for a pose, for pictures and VoiceOver.
pub fn pose_key(p: &str) -> Option<Pose> {
    Some(match p {
        "work" => Pose::Work,
        "read" => Pose::Read,
        "build" => Pose::Build,
        "think" => Pose::Think,
        "talk" => Pose::Talk,
        "tea" => Pose::Tea,
        "sleep" => Pose::Sleep,
        "fly" => Pose::Fly,
        "ask" => Pose::Ask,
        "yay" => Pose::Yay,
        "sad" => Pose::Sad,
        _ => return None,
    })
}

#[allow(dead_code)]
fn _unused(a: f32) -> f32 {
    lerp(a, smooth(0.0, 1.0, a), 0.5)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::birds::Kind;

    #[test]
    fn looks_fall_back_and_keep_unknown_words() {
        let l = look_of(3, 2, Some("tiara"), 3, "Builder");
        assert_eq!(l.outfit, Outfit::Hat);
        let l = look_of(3, 2, Some("beret"), 3, "Builder");
        assert_eq!(l.outfit, Outfit::Beret);
        assert_eq!(l.kind, Kind::of(3));
    }

    #[test]
    fn reviewers_look_harder_to_please() {
        let a = mood_of(Kind::Rook, "Writer");
        let b = mood_of(Kind::Rook, "Reviewer");
        assert!(b[0] > a[0] && b[1] > a[1]);
    }

    #[test]
    fn poses_follow_what_is_true() {
        use crate::activity::{Doing, Moment};
        use crate::birds::Act;
        assert_eq!(pose_of(Act::Work, Some(Doing::Run), None, false, 0.0), Pose::Build);
        assert_eq!(pose_of(Act::Work, Some(Doing::Read), None, false, 0.0), Pose::Read);
        assert_eq!(pose_of(Act::Work, None, Some(Moment::Done), false, 0.0), Pose::Yay);
        assert_eq!(pose_of(Act::Work, None, Some(Moment::Failed), false, 0.0), Pose::Sad);
        assert_eq!(pose_of(Act::Rest, None, None, false, 1.0), Pose::Sleep);
        assert_eq!(pose_of(Act::Ask, None, None, false, 0.0), Pose::Ask);
        assert_eq!(pose_of(Act::Work, None, None, true, 0.0), Pose::Sleep);
    }
}

#[cfg(test)]
mod more_tests {
    use super::*;

    #[test]
    fn every_place_has_an_outfit_and_every_kind_a_mood() {
        for p in 0..9 {
            let _ = outfit_for(p);
        }
        for k in 0..8u64 {
            let m = mood_of(crate::birds::Kind::of(k), "Helper");
            assert!(m[0] >= -0.12 && m[0] <= 0.5);
        }
    }

    #[test]
    fn calm_birds_hold_still() {
        let look = look_of(2, 3, None, 3, "Builder");
        let mut b = Bird::new(look, 0.3);
        b.set(Pose::Build, 0.0);
        // under Calm the scene's clock stands still (4.0), whatever the frame time
        b.tick(0.1, 4.0, None, true);
        let a: Vec<f32> = b.s.iter().map(|s| s.x).collect();
        b.tick(0.25, 4.0, None, true);
        let c: Vec<f32> = b.s.iter().map(|s| s.x).collect();
        for (x, y) in a.iter().zip(c.iter()) {
            assert!((x - y).abs() < 1e-3, "a calm bird moved: {x} -> {y}");
        }
    }

    #[test]
    fn inside_a_room_only_that_room_and_the_whole_bird_show() {
        let kinds = [crate::birds::Kind::of(1), crate::birds::Kind::of(2), crate::birds::Kind::Heron, crate::birds::Kind::Kiwi];
        for place in 0..9 {
            let h = world::build_inside(&RoomSpec { place, rug: 0xffffff, lived: true });
            assert_eq!(h.rooms.len(), 1, "one room");
            assert!(h.attic.is_empty() && h.top <= RH + 0.01, "no roof");
            // the room's own walls reach past any view: nothing of the house behind
            for (w, ht) in [(980.0f32, 640.0f32), (1180.0, 785.0), (1440.0, 900.0), (1920.0, 1080.0), (1100.0, 1100.0), (1500.0, 640.0)] {
                for text in [1.0f32, 1.5] {
                    let panel = (w * 0.54).min(700.0 * text.min(1.2));
                    let aspect = (w - panel) / (ht - 60.0);
                    for k in kinds {
                        let look = Look { kind: k, ..look_of(3, 2, None, place, "") };
                        let who = [Who { id: 1, look, pose: Pose::Tea, room: 0, name: String::new(), away: false, shelf: 0, tray: true, web: false, blind: false }];
                        let (eye, at) = aim(Shot::Inside, &h, aspect, 0.0, 0.0, &who, &HashMap::new());
                        let view = M4::look_at(eye, at, v3(0.0, 1.0, 0.0));
                        let vp = M4::perspective(28.0, aspect, 0.1, 80.0).mul(&view);
                        let home = home_of(&h.rooms[0]);
                        let tall = match k { crate::birds::Kind::Heron => 1.62, crate::birds::Kind::Kiwi => 1.2, _ => 1.4 } * BIRD_SCALE + 0.1;
                        for p in [home + v3(0.0, tall, 0.0), home, home + v3(-0.7, 0.8, 0.0), home + v3(0.7, 0.8, 0.0)] {
                            let q = vp.project(p);
                            assert!(q.x.abs() < 0.97 && q.y.abs() < 0.97, "place {place} {w}x{ht} at {text}: bird point {p:?} out of view ({q:?}) eye {eye:?} at {at:?} aspect {aspect}");
                        }
                        // the camera stays inside the room's walls
                        assert!(eye.x.abs() < RW / 2.0 && eye.y > 0.0 && eye.y < RH, "camera inside");
                    }
                }
            }
        }
    }

    #[test]
    fn nothing_on_the_wall_sits_behind_a_birds_head() {
        let kinds = [crate::birds::Kind::of(1), crate::birds::Kind::of(2), crate::birds::Kind::of(3), crate::birds::Kind::Heron, crate::birds::Kind::Kiwi];
        let mut shown_any = 0;
        for place in 0..9 {
            let h = world::build_inside(&RoomSpec { place, rug: 0xffffff, lived: true });
            for (w, ht) in [(980.0f32, 640.0f32), (1180.0, 785.0), (1440.0, 900.0), (1920.0, 1080.0), (1100.0, 1100.0)] {
                let aspect = (w - (w * 0.54).min(700.0)) / (ht - 60.0);
                for k in kinds {
                    let look = Look { kind: k, ..look_of(3, 2, None, place, "") };
                    let who = Who { id: 1, look, pose: Pose::Tea, room: 0, name: String::new(), away: false, shelf: 3, tray: true, web: true, blind: false };
                    let cam = aim(Shot::Inside, &h, aspect, 0.0, 0.0, std::slice::from_ref(&who), &HashMap::new());
                    let head = head_box(&h, &cam, aspect, Some(&who)).unwrap();
                    for (p, show) in h.pieces.iter().zip(shown_pieces(&h, &cam, aspect, Some(&who))) {
                        if show {
                            shown_any += 1;
                            assert!(!(on_wall(p) && head.intersects(screen_box(p.lo, p.hi, &cam, aspect))), "place {place} {w}x{ht} {k:?}: a wall thing behind the head");
                        }
                    }
                }
            }
        }
        assert!(shown_any > 200, "rooms keep their furniture ({shown_any})");
    }

    #[test]
    fn home_shows_all_nine_rooms_and_the_roof_at_once() {
        let rooms: Vec<RoomSpec> = (0..9).map(|p| RoomSpec { place: p, rug: 0xffffff, lived: true }).collect();
        let h = world::build_house(&rooms);
        for (w, ht) in [(980.0f32, 640.0f32), (1180.0, 785.0), (1280.0, 820.0), (1440.0, 900.0), (1920.0, 1080.0)] {
            let panel = if w < 1000.0 { 372.0 } else { 400.0 };
            assert!(panel / w <= 0.4, "the panel takes 40% at most");
            let aspect = (w - panel) / (ht - 0.0);
            let (eye, at) = aim(Shot::House { scroll: 0.0 }, &h, aspect, 0.0, 0.0, &[], &HashMap::new());
            let vp = M4::perspective(28.0, aspect, 0.1, 80.0).mul(&M4::look_at(eye, at, v3(0.0, 1.0, 0.0)));
            for r in &h.rooms {
                for c in [v3(r.x - RW / 2.0, r.y, RD / 2.0), v3(r.x + RW / 2.0, r.y + RH, RD / 2.0)] {
                    let q = vp.project(c);
                    assert!(q.x.abs() <= 1.0 && q.y.abs() <= 1.0, "{w}x{ht}: a room's corner {c:?} is out of view");
                }
            }
            let ridge = vp.project(v3(0.0, h.top, 0.0));
            assert!(ridge.y <= 1.0, "{w}x{ht}: the roof is in view");
        }
    }

    #[test]
    fn a_full_table_hides_no_face() {
        // a bird is about 1.1 wide: birds on the same row never overlap,
        // and past five the back row stands a step up behind the gaps
        for n in 1..=9 {
            let spots: Vec<V3> = (0..n).map(|i| table_spot(i, n)).collect();
            for i in 0..n {
                for j in i + 1..n {
                    let (a, b) = (spots[i], spots[j]);
                    if (a.z - b.z).abs() < 0.01 {
                        assert!((a.x - b.x).abs() >= 1.15 || n <= 5 && (a.x - b.x).abs() >= 0.94, "{n} seats: {i} and {j} overlap");
                    }
                }
            }
            if n > 5 {
                assert!(spots.iter().any(|p| p.z < 0.0 && p.y > 0.5), "a raised back row");
            }
        }
    }

    #[test]
    fn calm_birds_still_blink() {
        let look = look_of(3, 2, None, 0, "");
        let mut b = Bird::new(look, 0.3);
        b.gentle = true;
        b.set(Pose::Tea, 0.0);
        // under Calm the springs hold, but over ten seconds the lids close at least once
        let mut shut = false;
        for k in 0..200 {
            b.tick(0.05, k as f32 * 0.05, None, true);
            shut |= b.blinking();
        }
        assert!(shut, "a calm bird still blinks");
    }

    #[test]
    fn a_house_for_any_count_of_agents() {
        for n in [0usize, 1, 3, 7, 9, 10, 14, 27] {
            let rooms: Vec<RoomSpec> = (0..n.max(1)).map(|i| RoomSpec { place: i % 9, rug: 0xffcc00, lived: i < n }).collect();
            let h = world::build_house(&rooms);
            assert_eq!(h.rooms.len(), rooms.len());
            assert_eq!(h.floors, world::floors_for(rooms.len()));
        }
    }
}
