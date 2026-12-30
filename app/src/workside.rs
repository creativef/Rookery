//! The right side of an agent's page: its room while there is nothing to
//! look at, its work when there is. A finished job's changes open here and
//! stay until the person closes them.
//!
//! The side never changes under the pointer: newer work waits until the
//! pointer is elsewhere, or until "Newer changes" is pressed.

use std::collections::HashMap;

use egui::{Rect, RichText, Sense, Stroke, Vec2};

use crate::model::{App, Tab_};
use crate::theme::{ts, AMBER, BG_LINE, BG_PANEL, CREAM, FOG};

/// The narrowest the chat gets beside work (at the usual text size).
pub const CHAT_MIN: f32 = 380.0;
/// The narrowest the work gets beside the chat.
pub const WORK_MIN: f32 = 480.0;
/// The chat's share of the window until the person drags the line.
pub const CHAT_SHARE: f32 = 0.42;
/// How far one arrow key moves the line.
const STEP: f32 = 24.0;

#[derive(Default)]
pub struct WorkSide {
    /// Changes shown, and not closed yet: agent -> run.
    pub open: HashMap<u64, u64>,
    /// Newer changes waiting for the pointer to leave the side.
    pub fresh: HashMap<u64, u64>,
    /// The chat's share of the window, once dragged.
    pub share: Option<f32>,
    /// In a window too small for both: the work is up, not the chat.
    pub work_up: bool,
}

impl WorkSide {
    /// A job ended with changes.
    pub fn arrived(&mut self, agent: u64, run: u64) {
        self.fresh.insert(agent, run);
    }

    /// Show this run now (its card was pressed).
    pub fn show(&mut self, agent: u64, run: u64) {
        self.fresh.remove(&agent);
        self.open.insert(agent, run);
        self.work_up = true;
    }

    pub fn close(&mut self, agent: u64) {
        self.fresh.remove(&agent);
        self.open.remove(&agent);
        self.work_up = false;
    }

    /// What to keep in the file: the newest unclosed run of each agent.
    pub fn saved(&self) -> HashMap<u64, u64> {
        let mut m = self.open.clone();
        m.extend(self.fresh.iter().map(|(a, r)| (*a, *r)));
        m
    }
}

/// What the right side of an agent's page shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    Bird,
    Changes(u64),
}

/// The rule: changes not closed yet, while their safety copy is kept; else the bird.
pub fn side_for(open: Option<u64>, kept: impl Fn(u64) -> bool) -> Side {
    match open {
        Some(run) if kept(run) => Side::Changes(run),
        _ => Side::Bird,
    }
}

/// How an agent's page is laid out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Layout {
    Bird,
    /// Both, the chat this wide.
    Split(f32, u64),
    /// No room for both: one at a time.
    One(u64),
}

/// The chat's width beside work, or None when both don't fit.
pub fn chat_width(screen: f32, share: Option<f32>, text: u32) -> Option<f32> {
    let least = CHAT_MIN * (text as f32 / 100.0).max(1.0);
    let most = screen - WORK_MIN;
    (least <= most).then(|| (screen * share.unwrap_or(CHAT_SHARE)).clamp(least, most).round())
}

/// The agent whose page is on screen, if one is.
fn on_page(app: &App) -> Option<u64> {
    let plain = app.onboarded && !app.draft.open && !app.shift_setup.open && !app.house.watch;
    (plain && app.tab == Tab_::Agents && app.house.in_agent).then(|| app.agents.get(app.selected).map(|a| a.id)).flatten()
}

pub fn layout(app: &App, screen: f32) -> Layout {
    let Some(id) = on_page(app) else { return Layout::Bird };
    match side_for(app.house.side.open.get(&id).copied(), |run| crate::changes::load(id, run).is_some()) {
        Side::Bird => Layout::Bird,
        Side::Changes(run) => match chat_width(screen, app.house.side.share, app.text_size) {
            Some(w) => Layout::Split(w, run),
            None => Layout::One(run),
        },
    }
}

/// Once a frame, before the page is laid out: newer changes take their
/// place, unless the pointer is over the side the person is looking at.
pub fn settle(ctx: &egui::Context, app: &mut App) {
    if app.house.side.fresh.is_empty() {
        return;
    }
    let screen = ctx.screen_rect();
    let looking = on_page(app).filter(|_| {
        let side = match layout(app, screen.width()) {
            Layout::One(_) if app.house.side.work_up => screen,
            Layout::One(_) => return false,
            Layout::Split(w, _) => Rect::from_min_max(egui::pos2(w, screen.top()), screen.max),
            Layout::Bird => Rect::from_min_max(egui::pos2(crate::home::panel_width(app, screen.width()), screen.top()), screen.max),
        };
        ctx.input(|i| i.viewport().focused != Some(false)) && ctx.pointer_latest_pos().is_some_and(|p| side.contains(p))
    });
    let side = &mut app.house.side;
    let ready: Vec<(u64, u64)> = side.fresh.iter().filter(|(a, _)| Some(**a) != looking).map(|(a, r)| (*a, *r)).collect();
    for (a, r) in ready {
        side.fresh.remove(&a);
        side.open.insert(a, r);
    }
}

/// A card for `run` was pressed. True when the side takes it (its agent's
/// page is up); a room keeps the sheet.
pub fn take(app: &mut App, agent: u64, run: u64) -> bool {
    let here = on_page(app) == Some(agent);
    if here {
        app.house.side.show(agent, run);
    }
    here
}

/// Esc: close the work first. True when there was work to close.
pub fn esc(app: &mut App, screen: f32) -> bool {
    let up = match layout(app, screen) {
        Layout::Bird => false,
        Layout::Split(..) => true,
        Layout::One(_) => app.house.side.work_up,
    };
    if let (true, Some(id)) = (up, on_page(app)) {
        app.house.side.close(id);
    }
    up
}

/// The work, in the space right of the chat.
pub fn panel(ui: &mut egui::Ui, app: &mut App, run: u64) {
    let Some(id) = on_page(app) else { return };
    let all = ui.max_rect();
    let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(all.shrink2(Vec2::new(24.0, 18.0))));
    ui.painter().rect_filled(all, 0.0, BG_PANEL());
    inside.horizontal(|ui| {
        ui.set_min_height(40.0);
        ui.label(RichText::new("Changes").color(CREAM()).size(ts(20.0)).family(crate::theme::strong_family()));
        newer(ui, app, id);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if crate::icons::icon_button(ui, crate::icons::Icon::Cross, FOG(), 30.0, "Close the changes (Esc)").clicked() {
                app.house.side.close(id);
            }
        });
    });
    crate::changes_ui::side(&mut inside, app, id, run);
    divider(ui, app, all);
}

/// "Newer changes", while the pointer keeps them waiting.
fn newer(ui: &mut egui::Ui, app: &mut App, id: u64) {
    if let Some(run) = app.house.side.fresh.get(&id).copied() {
        if crate::widgets::quiet(ui, "Newer changes").clicked() {
            app.house.side.show(id, run);
        }
    }
}

/// Chat or Changes, in a window with room for one. A dot on Chat says the
/// agent is waiting for an answer there.
pub fn switch(ui: &mut egui::Ui, app: &mut App, run: u64, asks: bool) {
    let Some(id) = on_page(app) else { return };
    let n = crate::changes::load(id, run).map_or(0, |s| s.files.len());
    // drawn from the right: close, Changes, Chat
    ui.spacing_mut().item_spacing.x = 4.0;
    let up = app.house.side.work_up;
    if up && crate::icons::icon_button(ui, crate::icons::Icon::Cross, FOG(), 30.0, "Close the changes (Esc)").clicked() {
        app.house.side.close(id);
        return;
    }
    if crate::home::tab_word(ui, &format!("Changes {n}"), up).clicked() {
        app.house.side.work_up = true;
    }
    let chat = crate::home::tab_word(ui, "Chat", !up);
    if asks && up {
        ui.painter().circle_filled(chat.rect.right_top() + Vec2::new(-7.0, 9.0), 4.5, crate::theme::EMBER());
    }
    if chat.clicked() {
        app.house.side.work_up = false;
    }
    newer(ui, app, id);
}

/// The line between the chat and the work: drag it, or focus it and use the
/// left and right arrows. A double-click puts it back.
fn divider(ui: &mut egui::Ui, app: &mut App, all: Rect) {
    let screen = ui.ctx().screen_rect().width();
    let r = Rect::from_min_size(all.min, Vec2::new(8.0, all.height()));
    let resp = ui.interact(r, egui::Id::new("chat_work_line"), Sense::click_and_drag());
    crate::widgets::named(ui, &resp, egui::WidgetType::Slider, "Line between the chat and the changes. Left and right arrows move it", None);
    let hot = resp.hovered() || resp.dragged();
    if hot {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    let line = if hot { Stroke::new(2.0_f32, AMBER()) } else { Stroke::new(1.0_f32, BG_LINE()) };
    ui.painter().vline(all.left() + line.width / 2.0, all.y_range(), line);
    let mut to = None;
    if resp.dragged() {
        to = resp.interact_pointer_pos().map(|p| p.x);
    }
    if resp.has_focus() {
        ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
        let n = ui.input_mut(|i| i.count_and_consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) as f32 - i.count_and_consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) as f32);
        if n != 0.0 {
            to = Some(all.left() + n * STEP);
        }
    }
    if resp.double_clicked() {
        app.house.side.share = None;
    } else if let Some(x) = to {
        // keep what fits, so the line never sticks past its end
        if let Some(w) = chat_width(screen, Some(x / screen), app.text_size) {
            app.house.side.share = Some(w / screen);
        }
    }
    if resp.dragged() || resp.double_clicked() || to.is_some() {
        ui.ctx().request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Approval, ApprovalState, Message, MsgKind, MsgPart, Speaker};
    use egui::{Event, Key, Modifiers, PointerButton, Pos2};

    fn page(view: &str) -> (egui::Context, App) {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        crate::theme::allow_relayout(&ctx);
        let mut app = App::demo();
        app.onboarded = true;
        crate::apply_view(&mut app, view);
        (ctx, app)
    }

    fn draw(ctx: &egui::Context, app: &mut App, size: Vec2, events: Vec<Event>) {
        crate::work::SPOTS.with(|s| s.borrow_mut().clear());
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), events, ..Default::default() };
        let _ = ctx.run(input, |ctx| {
            crate::work::SPOTS.with(|s| s.borrow_mut().clear());
            crate::shell::shell(ctx, app);
        });
    }

    fn key(k: Key) -> Event {
        Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }
    }

    fn spot(name: &str) -> Option<Rect> {
        crate::work::SPOTS.with(|s| s.borrow().iter().rev().find(|(n, _)| n == name).map(|(_, r)| *r))
    }

    const WIDE: Vec2 = Vec2::new(1280.0, 800.0);

    #[test]
    fn the_side_shows_unclosed_changes_while_their_copy_is_kept_and_else_the_bird() {
        assert_eq!(side_for(None, |_| true), Side::Bird);
        assert_eq!(side_for(Some(4), |_| true), Side::Changes(4));
        assert_eq!(side_for(Some(4), |_| false), Side::Bird);
    }

    #[test]
    fn the_chat_and_the_work_keep_their_least_widths_or_take_turns() {
        assert_eq!(chat_width(1280.0, None, 100), Some(538.0));
        assert_eq!(chat_width(1280.0, Some(0.05), 100), Some(CHAT_MIN), "never narrower");
        assert_eq!(chat_width(1280.0, Some(0.95), 100), Some(1280.0 - WORK_MIN));
        assert_eq!(chat_width(980.0, None, 100), Some(412.0), "both fit in the smallest window");
        assert_eq!(chat_width(980.0, None, 140), None, "at large text they take turns");
    }

    #[test]
    fn a_finished_jobs_changes_open_beside_the_chat_and_stay_until_closed() {
        let (ctx, mut app) = page("changes");
        let id = app.agents[0].id;
        for _ in 0..3 {
            draw(&ctx, &mut app, WIDE, vec![]);
        }
        assert_eq!(layout(&app, WIDE.x), Layout::Split(538.0, 4242));
        // away and back: still there
        crate::home::back_to_house(&mut app);
        draw(&ctx, &mut app, WIDE, vec![]);
        assert_eq!(layout(&app, WIDE.x), Layout::Bird, "Home has its own scene");
        crate::home::step_in(&mut app, 0);
        draw(&ctx, &mut app, WIDE, vec![]);
        assert_eq!(layout(&app, WIDE.x), Layout::Split(538.0, 4242));
        // Esc closes the work first, then leaves the agent
        draw(&ctx, &mut app, WIDE, vec![key(Key::Escape)]);
        assert_eq!(layout(&app, WIDE.x), Layout::Bird);
        assert!(app.house.in_agent);
        draw(&ctx, &mut app, WIDE, vec![key(Key::Escape)]);
        assert!(!app.house.in_agent);
        // its card opens it again, beside the chat and not in a sheet
        crate::home::step_in(&mut app, 0);
        assert!(take(&mut app, id, 4242));
        assert_eq!(layout(&app, WIDE.x), Layout::Split(538.0, 4242));
        // on another page the sheet takes it
        app.tab = Tab_::Channels;
        assert!(!take(&mut app, id, 4242));
    }

    #[test]
    fn newer_changes_wait_while_the_pointer_is_over_the_side() {
        let (ctx, mut app) = page("changes");
        let id = app.agents[0].id;
        draw(&ctx, &mut app, WIDE, vec![]);
        draw(&ctx, &mut app, WIDE, vec![Event::PointerMoved(Pos2::new(900.0, 400.0))]);
        app.house.side.arrived(id, 4343);
        draw(&ctx, &mut app, WIDE, vec![]);
        assert_eq!(app.house.side.open.get(&id), Some(&4242), "not under the pointer");
        assert_eq!(app.house.side.saved().get(&id), Some(&4343), "but a restart keeps the newer one");
        draw(&ctx, &mut app, WIDE, vec![Event::PointerMoved(Pos2::new(200.0, 400.0))]);
        draw(&ctx, &mut app, WIDE, vec![]);
        assert_eq!(app.house.side.open.get(&id), Some(&4343));
        // an agent that isn't on screen never waits
        let other = app.agents[1].id;
        app.house.side.arrived(other, 7);
        draw(&ctx, &mut app, WIDE, vec![Event::PointerMoved(Pos2::new(900.0, 400.0))]);
        assert_eq!(app.house.side.open.get(&other), Some(&7));
    }

    #[test]
    fn the_line_drags_moves_with_the_arrows_and_goes_back_on_a_double_click() {
        let (ctx, mut app) = page("changes");
        for _ in 0..3 {
            draw(&ctx, &mut app, WIDE, vec![]);
        }
        let press = |x: f32, down: bool| Event::PointerButton { pos: Pos2::new(x, 300.0), button: PointerButton::Primary, pressed: down, modifiers: Modifiers::NONE };
        draw(&ctx, &mut app, WIDE, vec![Event::PointerMoved(Pos2::new(541.0, 300.0))]);
        draw(&ctx, &mut app, WIDE, vec![press(541.0, true)]);
        draw(&ctx, &mut app, WIDE, vec![Event::PointerMoved(Pos2::new(640.0, 300.0))]);
        draw(&ctx, &mut app, WIDE, vec![press(640.0, false)]);
        let w = |app: &App| match layout(app, WIDE.x) {
            Layout::Split(w, _) => w,
            l => panic!("{l:?}"),
        };
        assert!((w(&app) - 640.0).abs() < 4.0, "{}", w(&app));
        let was = w(&app);
        ctx.memory_mut(|m| m.request_focus(egui::Id::new("chat_work_line")));
        draw(&ctx, &mut app, WIDE, vec![]);
        draw(&ctx, &mut app, WIDE, vec![key(Key::ArrowLeft)]);
        assert!((w(&app) - (was - STEP)).abs() < 1.5, "{} then {}", was, w(&app));
        let x = w(&app) + 3.0;
        for _ in 0..2 {
            draw(&ctx, &mut app, WIDE, vec![Event::PointerMoved(Pos2::new(x, 300.0)), press(x, true)]);
            draw(&ctx, &mut app, WIDE, vec![press(x, false)]);
        }
        assert_eq!(app.house.side.share, None);
    }

    #[test]
    fn what_is_open_and_the_width_survive_a_restart() {
        let (_, mut app) = page("changes");
        let id = app.agents[0].id;
        app.house.side.show(id, 4242);
        app.house.side.share = Some(0.5);
        app.house.side.open.insert(999_999, 1);
        let json = crate::persist::snapshot_json(&app);
        let mut again = App::demo();
        crate::persist::apply_json(&mut again, &json);
        assert_eq!(again.house.side.open, HashMap::from([(id, 4242)]), "a deleted agent's is dropped");
        assert_eq!(again.house.side.share, Some(0.5));
        // a file from before this has neither
        let mut v: serde_json::Value = serde_json::from_str(&json).unwrap();
        v.as_object_mut().unwrap().remove("work_open");
        v.as_object_mut().unwrap().remove("chat_share");
        let mut old = App::demo();
        crate::persist::apply_json(&mut old, &v.to_string());
        assert_eq!(old.agents.len(), app.agents.len());
        assert!(old.house.side.open.is_empty() && old.house.side.share.is_none());
    }

    #[test]
    fn the_message_box_stays_in_the_window_under_any_request() {
        for (view, text) in [("agent", 100), ("agent", 140), ("changes", 100), ("changes", 140), ("addon-send-long", 100), ("addon-send-long", 140), ("stuck", 100), ("agent-cap", 100)] {
            let size = Vec2::new(980.0, 640.0);
            let (ctx, mut app) = page(view);
            app.text_size = text;
            crate::theme::set_text_scale(&ctx, text);
            for _ in 0..5 {
                draw(&ctx, &mut app, size, vec![]);
            }
            crate::theme::set_text_scale(&ctx, 100);
            let r = spot("composer-field").unwrap_or_else(|| panic!("{view} at {text}%: no message box"));
            assert!(r.bottom() <= size.y, "{view} at {text}%: the box is {r:?}");
        }
    }

    #[test]
    fn requests_queue_above_the_box_oldest_first() {
        let (ctx, mut app) = page("agent");
        let first = app.agents[0].messages.iter().find(|m| app.need_of_msg(0, m)).map(|m| m.id).unwrap();
        app.seed_counter += 1;
        let late = app.seed_counter + 1_000_000;
        app.agents[0].messages.push(Message { id: late, speaker: Speaker::Agent, who: "Quill".into(), text: "x".into(), kind: MsgKind::Approval, time: "now".into(), delivered: true, attachments: Vec::new() });
        app.agents[0].parts.insert(late, MsgPart::Approval(Approval { action: "The newest request".into(), detail: "ls".into(), state: ApprovalState::Pending, grant: String::new() }));
        let words = |ctx: &egui::Context, app: &mut App| {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, WIDE)), ..Default::default() };
            let o = ctx.run(input, |ctx| crate::shell::shell(ctx, app));
            fn walk(s: &egui::Shape, out: &mut String) {
                match s {
                    egui::Shape::Vec(v) => v.iter().for_each(|x| walk(x, out)),
                    egui::Shape::Text(t) => out.push_str(&format!("{}\n", t.galley.text())),
                    _ => {}
                }
            }
            let mut out = String::new();
            o.shapes.iter().for_each(|c| walk(&c.shape, &mut out));
            out
        };
        words(&ctx, &mut app);
        let t = words(&ctx, &mut app);
        assert!(t.contains("1 of 3 waiting for you"), "{t}");
        assert!(!t.contains("The newest request"), "one at a time");
        // a notice or a search for the newest brings that one up
        app.board_ui.jump_to = Some(late);
        words(&ctx, &mut app);
        let t = words(&ctx, &mut app);
        assert!(t.contains("3 of 3 waiting for you") && t.contains("The newest request"), "{t}");
        // answered: back to the oldest
        app.answer_approval(0, late, false);
        words(&ctx, &mut app);
        assert!(words(&ctx, &mut app).contains("1 of 2 waiting for you"));
        assert!(app.agents[0].messages.iter().any(|m| m.id == first));
    }
}
