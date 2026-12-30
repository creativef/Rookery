// Rookery — the actions under an answer, in one row that owns its space:
// thumbs, "Have someone check this", "Turn this into a skill" and what the
// answer cost, left to right under the answer's words, all in the same
// quiet ink, size and line. What doesn't fit goes into "More". The row's
// space is kept whether or not it shows, so nothing moves on hover, and
// nothing is ever drawn over the answer, the message box or each other.

use egui::{Pos2, Rect, Sense, Stroke, Vec2};

use crate::lessons::Place;
use crate::model::App;
use crate::theme::*;

/// Where the answer is.
#[derive(Clone, Copy)]
pub enum Of {
    /// In an agent's chat: the agent's index.
    Chat(usize),
    Room,
}

#[derive(Clone, PartialEq)]
enum Item {
    Thumbs,
    Check,
    Checking(String),
    Skill,
    ReadAloud,
    StopReading,
    Share,
    Cost(String),
}

const GAP: f32 = 16.0;

fn font() -> egui::FontId {
    egui::FontId::proportional(ts(13.0))
}

/// The row's height: one thumb.
pub fn height() -> f32 {
    ts(14.0) * 1.45
}

fn items(app: &App, of: Of, place: Place, msg: u64) -> Vec<Item> {
    let mut v = Vec::new();
    if crate::lessons_ui::has_thumbs(app, place, msg) {
        v.push(Item::Thumbs);
    }
    if let Of::Chat(idx) = of {
        match crate::secondop::check_state(app, msg) {
            Some(s) => v.push(Item::Checking(s)),
            None => v.push(Item::Check),
        }
        if crate::showme_ui::skill_ok(app, idx, msg) {
            v.push(Item::Skill);
        }
        if crate::shell::is_newest_answer(app, idx, msg) {
            v.push(if crate::speech::reading() == Some(msg) { Item::StopReading } else { Item::ReadAloud });
            v.push(Item::Share);
        }
    }
    if let Some(j) = app.answer_cost(msg) {
        v.push(Item::Cost(crate::spend::cost_line(j)));
    }
    v
}

fn words(i: &Item) -> &str {
    match i {
        Item::Check => "Have someone check this",
        Item::Checking(s) | Item::Cost(s) => s,
        Item::Skill => "Turn this into a skill",
        Item::ReadAloud => "Read aloud",
        Item::StopReading => "Stop reading",
        Item::Share => "Share as card",
        Item::Thumbs => "",
    }
}

/// The row under one answer. `answer` is the answer's own area (pointing
/// at it shows the row), `left` where its words start.
pub fn bar(ui: &mut egui::Ui, app: &mut App, of: Of, place: Place, author: u64, msg: u64, answer: Rect, left: f32) {
    let list = items(app, of, place, msg);
    if list.is_empty() {
        return;
    }
    let s = height();
    let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), s), Sense::hover());
    let row = Rect::from_x_y_ranges(left..=row.right(), row.y_range());
    let ids: Vec<egui::Id> = (0..list.len()).map(|k| egui::Id::new(("answer_bar", msg, k))).collect();
    let more_id = egui::Id::new(("answer_bar_more", msg));
    let focused = ids.iter().chain([&more_id]).any(|id| ui.memory(|m| m.has_focus(*id)))
        || ui.memory(|m| m.has_focus(egui::Id::new(("thumb", place, msg, true))) || m.has_focus(egui::Id::new(("thumb", place, msg, false))));
    // the newest answer keeps its actions in view
    let newest = matches!(of, Of::Chat(idx) if crate::shell::is_newest_answer(app, idx, msg));
    let near = newest || crate::widgets::force_hover() || focused || ui.rect_contains_pointer(answer.union(row).expand2(Vec2::new(0.0, 4.0))) || ui.memory(|m| m.is_popup_open(more_id));

    // widths, and which fit: what can be pressed and doesn't fit goes into
    // More; words that only tell (the cost) are left out
    let w = |ui: &egui::Ui, i: &Item| match i {
        Item::Thumbs => 2.0 * s + 4.0,
        _ => ui.painter().layout_no_wrap(words(i).to_string(), font(), FOG()).size().x,
    };
    let more_w = ui.painter().layout_no_wrap("More".into(), font(), FOG()).size().x;
    let total: f32 = list.iter().map(|i| w(ui, i)).sum::<f32>() + GAP * (list.len() as f32 - 1.0);
    let limit = if total <= row.width() { row.right() } else { row.right() - more_w - GAP };
    let mut x = row.left();
    let mut placed: Vec<(usize, Rect)> = Vec::new();
    let mut over: Vec<Item> = Vec::new();
    for (k, i) in list.iter().enumerate() {
        let iw = w(ui, i);
        if x + iw <= limit + 0.5 {
            placed.push((k, Rect::from_min_size(Pos2::new(x, row.top()), Vec2::new(iw, s))));
            x += iw + GAP;
        } else if !matches!(i, Item::Thumbs | Item::Checking(_) | Item::Cost(_)) {
            over.push(i.clone());
        }
    }

    for (k, r) in placed {
        let i = &list[k];
        match i {
            Item::Thumbs => crate::lessons_ui::thumbs_at(ui, app, place, msg, r.min, s, near),
            Item::Checking(t) | Item::Cost(t) => {
                // a check in hand stays in view; the cost only while pointed at
                if near || matches!(i, Item::Checking(_)) {
                    let g = ui.painter().layout_no_wrap(t.clone(), font(), FOG());
                    ui.painter().galley(Pos2::new(r.left(), r.center().y - g.size().y / 2.0), g, FOG());
                }
            }
            _ => {
                if link(ui, ids[k], r, words(i), near).on_hover_text(tip(i)).clicked() {
                    act(app, of, author, msg, i);
                }
            }
        }
    }
    if !over.is_empty() {
        let r = Rect::from_min_size(Pos2::new(x, row.top()), Vec2::new(more_w, s));
        let resp = link(ui, more_id, r, "More", near);
        if resp.clicked() {
            ui.memory_mut(|m| m.toggle_popup(more_id));
        }
        egui::popup::popup_below_widget(ui, more_id, &resp, egui::PopupCloseBehavior::CloseOnClick, |ui| {
            ui.set_min_width(ts(13.0) * 14.0);
            for i in over {
                if ui.button(words(&i)).clicked() {
                    act(app, of, author, msg, &i);
                }
            }
        });
    }
}

fn act(app: &mut App, of: Of, author: u64, msg: u64, i: &Item) {
    match (i, of) {
        (Item::Check, _) => crate::secondop::check_now(app, author, msg),
        (Item::Skill, Of::Chat(idx)) => crate::showme_ui::skill_now(app, idx, msg),
        (Item::ReadAloud, Of::Chat(idx)) => {
            if let Some(m) = app.agents[idx].messages.iter().find(|m| m.id == msg) {
                crate::speech::read(msg, &m.text.clone());
            }
        }
        (Item::StopReading, _) => crate::speech::stop(),
        (Item::Share, Of::Chat(idx)) => crate::card::open(crate::card::Source::Answer(app.agents[idx].id, msg)),
        _ => {}
    }
}

fn tip(i: &Item) -> &'static str {
    match i {
        Item::Check => "Another agent reads it against what you asked; it's fixed once if needed, then looked at again",
        Item::Skill => "Make a skill from what it did: you review the steps, then try it",
        Item::ReadAloud => "In the Mac's own voice. The text stays on this Mac.",
        Item::Share => "A picture of this answer and your question, saved to Downloads and copied. No paths or keys.",
        _ => "",
    }
}

/// A quiet link: fog words, ink and underlined while pointed at, a ring
/// with focus. Tab reaches it even when the row is hidden.
fn link(ui: &mut egui::Ui, id: egui::Id, r: Rect, words: &str, shown: bool) -> egui::Response {
    let resp = ui.interact(r.expand2(Vec2::new(4.0, 0.0)), id, Sense::click());
    crate::widgets::named(ui, &resp, egui::WidgetType::Button, words, None);
    let hot = resp.hovered() || resp.has_focus();
    if shown || hot {
        let ink = if hot { CREAM() } else { FOG() };
        let g = ui.painter().layout_no_wrap(words.to_string(), font(), ink);
        let at = Pos2::new(r.left(), r.center().y - g.size().y / 2.0);
        let under = at.y + g.size().y + 1.0;
        let gw = g.size().x;
        ui.painter().galley(at, g, ink);
        if hot {
            ui.painter().line_segment([Pos2::new(r.left(), under), Pos2::new(r.left() + gw, under)], Stroke::new(1.0_f32, ink));
        }
        if resp.has_focus() {
            ui.painter().rect_stroke(r.expand2(Vec2::new(4.0, 1.0)), egui::Rounding::same(3.0), Stroke::new(1.5_f32, CREAM()));
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
