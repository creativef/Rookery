//! Birds in the menu bar: a perch mark in the Mac's menu bar (NSStatusItem)
//! that opens a small window under it. The window shows who's working, what
//! needs you (an approval can be allowed or denied right there), any night
//! shift, and quick ways into the app. Public AppKit only: a status item and
//! a borderless always-on-top egui window, nothing about the notch.

use egui::{Color32, RichText, Ui, Vec2};

use crate::model::{App, QueueState, Tab_};
use crate::theme::*;
use crate::work::NeedKind;

pub const PANEL_W: f32 = 340.0;

/// One thing the small window lists.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Working { agent: u64, name: String, doing: String },
    Need { agent: u64, msg: u64, name: String, kind: NeedKind, text: String },
    Shift { room: u64, text: String },
}

/// What the small window and the menu bar title show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Perch {
    pub rows: Vec<Row>,
    pub working: usize,
    pub needs: usize,
}

impl Perch {
    /// The count beside the mark: what needs you, else nothing (a quiet bar).
    pub fn title(&self) -> String {
        if self.needs > 0 {
            self.needs.to_string()
        } else {
            String::new()
        }
    }

    pub fn summary(&self) -> String {
        match (self.working, self.needs) {
            (0, 0) => "All resting".into(),
            (w, 0) => format!("{w} working"),
            (0, n) => format!("{n} need{} you", if n == 1 { "s" } else { "" }),
            (w, n) => format!("{w} working \u{b7} {n} need{} you", if n == 1 { "s" } else { "" }),
        }
    }
}

impl App {
    pub fn perch(&self) -> Perch {
        let mut p = Perch::default();
        for n in self.needs() {
            let a = &self.agents[n.agent];
            p.rows.push(Row::Need { agent: a.id, msg: n.msg, name: a.name.clone(), kind: n.kind, text: crate::truncate(&n.text, 140) });
            p.needs += 1;
        }
        for a in self.agents.iter().filter(|a| !a.archived) {
            if let Some(q) = a.queue.iter().find(|q| q.state == QueueState::Running) {
                let doing = match self.room_jobs.get(&q.id).and_then(|(room, _)| self.channels.iter().find(|c| c.id == *room)) {
                    Some(c) => format!("in {}: {}", c.name, q.text),
                    None => q.text.clone(),
                };
                p.rows.push(Row::Working { agent: a.id, name: a.name.clone(), doing: crate::truncate(&doing, 90) });
                p.working += 1;
            }
        }
        for s in self.shifts.iter().filter(|s| s.live()) {
            let room = self.channels.iter().find(|c| c.id == s.room).map(|c| c.name.clone()).unwrap_or_default();
            let done = s.count(crate::nightshift::TaskState::Done);
            let word = match s.state {
                crate::nightshift::ShiftState::Planning => "planning".to_string(),
                crate::nightshift::ShiftState::Review => "waiting for your Start".to_string(),
                crate::nightshift::ShiftState::Paused => format!("paused, {done} of {} done", s.tasks.len()),
                _ => format!("{done} of {} done", s.tasks.len()),
            };
            p.rows.push(Row::Shift { room: s.room, text: format!("Night shift in {room}: {word}") });
        }
        p
    }

    /// Open an agent's chat in the main window.
    pub fn open_agent(&mut self, agent: u64) {
        if let Some(i) = self.agents.iter().position(|a| a.id == agent) {
            self.tab = Tab_::Agents;
            self.selected = i;
            self.agents[i].unread = 0;
        }
    }
}

/// What a click in the small window asks for, done by the caller.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Go {
    Nothing,
    /// Bring the main window forward (after a tab or chat was picked).
    Show,
}

/// The small window's contents. Shared by the real window and the picture.
pub fn panel(ui: &mut Ui, app: &mut App) -> Go {
    let p = app.perch();
    let mut go = Go::Nothing;
    ui.spacing_mut().item_spacing.y = 6.0;
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(ts(18.0)), egui::Sense::hover());
        crate::icons::draw(ui.painter(), r, crate::icons::Icon::Perch, AMBER(), 1.0);
        ui.label(RichText::new("Rookery").color(CREAM()).size(ts(15.0)).family(strong_family()).strong());
    });
    // the count sits under the title, so large text never runs it into the name
    let tint = if p.needs > 0 { EMBER() } else if p.working > 0 { LAUREL() } else { FOG() };
    ui.add(egui::Label::new(RichText::new(p.summary()).color(tint).size(ts(12.5))).wrap());
    ui.add_space(2.0);
    let needs: Vec<&Row> = p.rows.iter().filter(|r| matches!(r, Row::Need { .. })).collect();
    let working: Vec<&Row> = p.rows.iter().filter(|r| matches!(r, Row::Working { .. })).collect();
    let shifts: Vec<&Row> = p.rows.iter().filter(|r| matches!(r, Row::Shift { .. })).collect();
    egui::ScrollArea::vertical().drag_to_scroll(false).id_salt("perch_rows").max_height(ts(13.0) * 26.0).auto_shrink([false, true]).show(ui, |ui| {
        if !needs.is_empty() {
            crate::widgets::section_label(ui, "Needs you");
            for r in needs.iter().take(6) {
                let Row::Need { agent, msg, name, kind, text } = r else { continue };
                crate::widgets::needs_frame().inner_margin(egui::Margin::symmetric(10.0, 8.0)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        if let Some(a) = app.agents.iter().find(|a| a.id == *agent) {
                            let (c, _) = ui.allocate_exact_size(Vec2::splat(ts(20.0)), egui::Sense::hover());
                            crate::icons::draw_avatar(ui.painter(), c, a.seed, a.palette);
                        }
                        ui.label(RichText::new(name).color(CREAM()).size(ts(13.0)).strong());
                        ui.label(RichText::new(kind.label()).color(EMBER()).size(ts(11.5)));
                    });
                    ui.add(egui::Label::new(RichText::new(text).color(FOG()).size(ts(12.0))).wrap());
                    ui.horizontal(|ui| {
                        if *kind == NeedKind::Approval {
                            if crate::widgets::ember_action(ui, crate::icons::Icon::Check, "Allow once").on_hover_text("For the rest of this run").clicked() {
                                if let Some(i) = app.agents.iter().position(|a| a.id == *agent) {
                                    app.answer_approval(i, *msg, true);
                                }
                            }
                            if crate::widgets::action(ui, crate::icons::Icon::Cross, "Deny", CORAL(), true).clicked() {
                                if let Some(i) = app.agents.iter().position(|a| a.id == *agent) {
                                    app.answer_approval(i, *msg, false);
                                }
                            }
                        }
                        if crate::widgets::quiet(ui, "Open").clicked() {
                            app.open_agent(*agent);
                            go = Go::Show;
                        }
                    });
                });
                ui.add_space(2.0);
            }
            if needs.len() > 6 && crate::widgets::quiet(ui, &format!("{} more in Work", needs.len() - 6)).clicked() {
                app.tab = Tab_::Tasks;
                go = Go::Show;
            }
            ui.add_space(4.0);
        }
        if !working.is_empty() {
            crate::widgets::section_label(ui, "Working");
            for r in &working {
                let Row::Working { agent, name, doing } = r else { continue };
                let who = app.agents.iter().find(|a| a.id == *agent).map(|a| (a.seed, a.palette));
                let resp = row(ui, LAUREL(), who, name, doing);
                if resp.clicked() {
                    app.open_agent(*agent);
                    go = Go::Show;
                }
            }
            ui.add_space(4.0);
        }
        if !shifts.is_empty() {
            for r in &shifts {
                let Row::Shift { room, text } = r else { continue };
                let resp = row(ui, AMBER(), None, "Night shift", text.trim_start_matches("Night shift "));
                if resp.clicked() {
                    if let Some(ci) = app.channels.iter().position(|c| c.id == *room) {
                        app.tab = Tab_::Channels;
                        app.selected_channel = ci;
                        crate::nightshift_ui::open(app, ci);
                        go = Go::Show;
                    }
                }
            }
            ui.add_space(4.0);
        }
        if p.rows.is_empty() {
            ui.label(RichText::new("Nobody is working and nothing is waiting on you.").color(FOG()).size(ts(12.5)));
            ui.add_space(4.0);
        }
    });
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        for (label, tab) in [("Open Rookery", None), ("Projects", Some(Tab_::Projects)), ("Work", Some(Tab_::Tasks)), ("Rooms", Some(Tab_::Channels)), ("Agents", Some(Tab_::Agents))] {
            if crate::widgets::quiet(ui, label).clicked() {
                if let Some(t) = tab {
                    app.tab = t;
                }
                go = Go::Show;
            }
        }
    });
    go
}

fn row(ui: &mut Ui, dot: Color32, who: Option<(u64, usize)>, name: &str, text: &str) -> egui::Response {
    let r = egui::Frame::none().inner_margin(egui::Margin::symmetric(6.0, 4.0)).rounding(R_INNER).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            // the agent's own bird, as everywhere else; a dot for the rest
            match who {
                Some((seed, palette)) => {
                    let (c, _) = ui.allocate_exact_size(Vec2::splat(ts(20.0)), egui::Sense::hover());
                    crate::icons::draw_avatar(ui.painter(), c, seed, palette);
                }
                None => {
                    let (c, _) = ui.allocate_exact_size(Vec2::splat(ts(8.0)), egui::Sense::hover());
                    ui.painter().circle_filled(c.center(), ts(3.5), dot);
                }
            }
            ui.label(RichText::new(name).color(CREAM()).size(ts(13.0)).strong());
            ui.add(egui::Label::new(RichText::new(text).color(FOG()).size(ts(12.0))).truncate());
        });
    });
    let hit = ui.interact(r.response.rect, ui.id().with(("perch_row", name, text)), egui::Sense::click());
    if hit.hovered() {
        ui.painter().rect_filled(r.response.rect, R_INNER, crate::theme::wash(10));
    }
    crate::widgets::named(ui, &hit, egui::WidgetType::Button, &format!("Open {name}"), None);
    hit.on_hover_cursor(egui::CursorIcon::PointingHand)
}

// ------------------------------------------------------------------ the mark

/// The perch mark as a black-on-clear picture `px` pixels square, for the
/// menu bar (macOS tints it as a template image). The same shape the app
/// draws: a cradle arc, a post, and the bird above.
pub fn mark_rgba(px: u32) -> Vec<u8> {
    let s = px as f32;
    let w = s * 0.085; // half the stroke
    let (cx, cy, rad) = (0.5 * s, 0.60 * s, 0.34 * s);
    let dot = (0.5 * s, 0.27 * s, 0.135 * s);
    let mut out = vec![0u8; (px * px * 4) as usize];
    for y in 0..px {
        for x in 0..px {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            // the arc: the lower half of a circle (y grows downward)
            let (dx, dy) = (fx - cx, fy - cy);
            let d_arc = if dy >= 0.0 { ((dx * dx + dy * dy).sqrt() - rad).abs() } else { ((dx.abs() - rad).powi(2) + dy * dy).sqrt() };
            // the post from the arc's centre down
            let (py0, py1) = (0.60 * s, 0.86 * s);
            let d_post = if fy < py0 { ((fx - cx).powi(2) + (fy - py0).powi(2)).sqrt() } else if fy > py1 { ((fx - cx).powi(2) + (fy - py1).powi(2)).sqrt() } else { (fx - cx).abs() };
            let d_line = d_arc.min(d_post) - w;
            let d_dot = ((fx - dot.0).powi(2) + (fy - dot.1).powi(2)).sqrt() - dot.2;
            let d = d_line.min(d_dot);
            let a = (0.5 - d).clamp(0.0, 1.0);
            let k = ((y * px + x) * 4) as usize;
            out[k + 3] = (a * 255.0).round() as u8;
        }
    }
    out
}

pub fn mark_png(px: u32) -> Vec<u8> {
    let mut png = Vec::new();
    let img = image::RgbaImage::from_raw(px, px, mark_rgba(px)).unwrap_or_default();
    let _ = image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png);
    png
}

// ------------------------------------------------------------------ the window

/// Draw the small window when it's open: a borderless window under the mark,
/// on top of the others, that goes away when you click elsewhere.
pub fn window(ctx: &egui::Context, app: &mut App) {
    #[cfg(target_os = "macos")]
    if native::take_toggle() {
        app.perch_open = !app.perch_open;
        app.perch_at = native::anchor();
        app.perch_seen_focus = false;
    }
    if !app.perch_open {
        return;
    }
    let (x, y) = app.perch_at.unwrap_or((ctx.screen_rect().right() - PANEL_W - 12.0, 30.0));
    let id = egui::ViewportId::from_hash_of("rookery_perch");
    let builder = egui::ViewportBuilder::default()
        .with_title("Rookery")
        .with_decorations(false)
        .with_resizable(false)
        .with_always_on_top()
        .with_taskbar(false)
        .with_inner_size([PANEL_W, 120.0])
        .with_position([x - PANEL_W / 2.0, y + 6.0]);
    let mut show_main = false;
    let mut close = false;
    ctx.show_viewport_immediate(id, builder, |ctx, _| {
        egui::CentralPanel::default().frame(egui::Frame::none().fill(BG_PANEL()).stroke(egui::Stroke::new(1.0_f32, BG_LINE())).inner_margin(egui::Margin::same(14.0))).show(ctx, |ui| {
            let go = panel(ui, app);
            show_main = go == Go::Show;
            // fit the window to what's in it
            let h = ui.min_rect().height() + 28.0;
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(PANEL_W, h.clamp(120.0, 560.0))));
        });
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(false));
        if focused {
            app.perch_seen_focus = true;
        } else if app.perch_seen_focus {
            close = true; // clicked somewhere else
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) || ctx.input(|i| i.viewport().close_requested()) {
            close = true;
        }
    });
    if show_main {
        close = true;
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
    }
    if close {
        app.perch_open = false;
    }
    // what it shows changes as agents work
    ctx.request_repaint_after(std::time::Duration::from_millis(500));
}

/// Put the mark in the menu bar (once), and keep its count current.
pub fn update(ctx: &egui::Context, app: &App) {
    #[cfg(target_os = "macos")]
    {
        native::install_once(ctx);
        native::set_title(&app.perch().title());
    }
    let _ = (ctx, app);
}

#[cfg(target_os = "macos")]
mod native {
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject};
    use objc2::{class, declare_class, msg_send, msg_send_id, mutability, sel, ClassType, DeclaredClass};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, OnceLock};

    static TOGGLE: AtomicBool = AtomicBool::new(false);
    static ANCHOR: Mutex<Option<(f32, f32)>> = Mutex::new(None);
    static CTX: OnceLock<egui::Context> = OnceLock::new();
    static ITEM: Mutex<usize> = Mutex::new(0);
    static TITLE: Mutex<Option<String>> = Mutex::new(None);

    declare_class!(
        struct PerchTarget;

        // SAFETY: NSObject has no subclassing rules; no ivars, no Drop.
        unsafe impl ClassType for PerchTarget {
            type Super = NSObject;
            type Mutability = mutability::InteriorMutable;
            const NAME: &'static str = "RookeryPerchTarget";
        }

        impl DeclaredClass for PerchTarget {}

        unsafe impl PerchTarget {
            #[method(perchClicked:)]
            fn clicked(&self, sender: *mut AnyObject) {
                // where the mark is, in egui's screen points (top-left origin)
                unsafe {
                    let win: *mut AnyObject = msg_send![sender, window];
                    if !win.is_null() {
                        let f: objc2_rect::Rect = msg_send![win, frame];
                        let screen: *mut AnyObject = msg_send![win, screen];
                        let sh = if screen.is_null() { 0.0 } else { let s: objc2_rect::Rect = msg_send![screen, frame]; s.size.height };
                        if let Ok(mut a) = ANCHOR.lock() {
                            *a = Some(((f.origin.x + f.size.width / 2.0) as f32, (sh - f.origin.y) as f32));
                        }
                    }
                }
                TOGGLE.store(true, Ordering::SeqCst);
                if let Some(c) = CTX.get() {
                    c.request_repaint();
                }
            }
        }
    );

    mod objc2_rect {
        #[repr(C)]
        #[derive(Clone, Copy)]
        pub struct Point {
            pub x: f64,
            pub y: f64,
        }
        #[repr(C)]
        #[derive(Clone, Copy)]
        pub struct Size {
            pub width: f64,
            pub height: f64,
        }
        #[repr(C)]
        #[derive(Clone, Copy)]
        pub struct Rect {
            pub origin: Point,
            pub size: Size,
        }
        unsafe impl objc2::Encode for Point {
            const ENCODING: objc2::Encoding = objc2::Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]);
        }
        unsafe impl objc2::Encode for Size {
            const ENCODING: objc2::Encoding = objc2::Encoding::Struct("CGSize", &[f64::ENCODING, f64::ENCODING]);
        }
        unsafe impl objc2::Encode for Rect {
            const ENCODING: objc2::Encoding = objc2::Encoding::Struct("CGRect", &[Point::ENCODING, Size::ENCODING]);
        }
    }

    pub fn take_toggle() -> bool {
        TOGGLE.swap(false, Ordering::SeqCst)
    }

    pub fn anchor() -> Option<(f32, f32)> {
        ANCHOR.lock().ok().and_then(|a| *a)
    }

    fn ns(s: &str) -> *mut AnyObject {
        let c = std::ffi::CString::new(s).unwrap_or_default();
        unsafe { msg_send![class!(NSString), stringWithUTF8String: c.as_ptr()] }
    }

    /// Never in tests, pictures or --try: those never touch the menu bar.
    pub fn install_once(ctx: &egui::Context) {
        if cfg!(test) || crate::demo_only() {
            return;
        }
        static DONE: std::sync::Once = std::sync::Once::new();
        DONE.call_once(|| unsafe {
            let _ = CTX.set(ctx.clone());
            let target: Retained<PerchTarget> = msg_send_id![PerchTarget::alloc(), init];
            let target: &'static PerchTarget = Box::leak(Box::new(target));
            let target_ptr = target as *const PerchTarget as *mut AnyObject;
            let bar: *mut AnyObject = msg_send![class!(NSStatusBar), systemStatusBar];
            // NSVariableStatusItemLength
            let item: *mut AnyObject = msg_send![bar, statusItemWithLength: -1.0f64];
            if item.is_null() {
                return;
            }
            let _: *mut AnyObject = msg_send![item, retain];
            let button: *mut AnyObject = msg_send![item, button];
            if button.is_null() {
                return;
            }
            let png = super::mark_png(36);
            let data: *mut AnyObject = msg_send![class!(NSData), dataWithBytes: png.as_ptr() as *const std::ffi::c_void, length: png.len()];
            let img: *mut AnyObject = msg_send![class!(NSImage), alloc];
            let img: *mut AnyObject = msg_send![img, initWithData: data];
            if !img.is_null() {
                let _: () = msg_send![img, setSize: objc2_rect::Size { width: 18.0, height: 18.0 }];
                let _: () = msg_send![img, setTemplate: true];
                let _: () = msg_send![button, setImage: img];
            }
            // NSImageLeft: the count sits after the mark
            let _: () = msg_send![button, setImagePosition: 2isize];
            let _: () = msg_send![button, setToolTip: ns("Rookery")];
            let _: () = msg_send![button, setTarget: target_ptr];
            let _: () = msg_send![button, setAction: sel!(perchClicked:)];
            if let Ok(mut i) = ITEM.lock() {
                *i = item as usize;
            }
        });
    }

    pub fn set_title(t: &str) {
        let Ok(mut last) = TITLE.lock() else { return };
        if last.as_deref() == Some(t) {
            return;
        }
        let item = ITEM.lock().map(|i| *i).unwrap_or(0) as *mut AnyObject;
        if item.is_null() {
            return;
        }
        unsafe {
            let button: *mut AnyObject = msg_send![item, button];
            if !button.is_null() {
                let _: () = msg_send![button, setTitle: ns(if t.is_empty() { "" } else { t })];
            }
        }
        *last = Some(t.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ApprovalState, MsgPart};

    #[test]
    fn the_mark_is_a_clear_picture_with_the_bird_and_the_cradle_in_it() {
        let px = 36;
        let m = mark_rgba(px);
        let at = |x: u32, y: u32| m[((y * px + x) * 4 + 3) as usize];
        assert_eq!(at(1, 1), 0, "the corners are clear");
        assert_eq!(at(18, 10), 255, "the bird is solid");
        assert!(at(18, 30) > 200, "the post");
        assert!(at(6, 22) > 120 || at(7, 22) > 120, "the left of the cradle");
        assert!(mark_png(36).starts_with(&[0x89, b'P', b'N', b'G']));
    }

    #[test]
    fn the_small_window_lists_needs_first_then_who_is_working_and_allow_works_from_it() {
        let mut app = App::demo();
        let p = app.perch();
        assert!(p.needs > 0 && p.working > 0, "the demo has both");
        assert!(matches!(p.rows[0], Row::Need { .. }), "what needs you comes first");
        assert_eq!(p.title(), p.needs.to_string());
        // allow the first approval the way the window's button does
        let (agent, msg) = p.rows.iter().find_map(|r| match r {
            Row::Need { agent, msg, kind: NeedKind::Approval, .. } => Some((*agent, *msg)),
            _ => None,
        }).expect("an approval to answer");
        let i = app.agents.iter().position(|a| a.id == agent).unwrap();
        app.answer_approval(i, msg, true);
        assert!(matches!(app.agents[i].parts.get(&msg), Some(MsgPart::Approval(a)) if a.state == ApprovalState::Allowed));
        assert_eq!(app.perch().needs, p.needs - 1);
        // and with nothing going on, the bar is quiet
        for a in &mut app.agents {
            a.messages.clear();
            a.queue.clear();
        }
        let q = app.perch();
        assert_eq!((q.title(), q.summary()), (String::new(), "All resting".to_string()));
    }
}
