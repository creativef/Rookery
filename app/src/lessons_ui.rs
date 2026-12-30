// Rookery — the person's side of learning: thumbs on answers, "What was
// wrong?", the quiet chat line with Undo, and "What I've learned from you".

use egui::{Color32, RichText, Stroke, Vec2};

use crate::icons::{draw, Icon};
use crate::lessons::{Place, Reason, Scope};
use crate::model::App;
use crate::theme::{BG_CARD_HI, BG_DEEP, BG_LINE, BG_PANEL, CREAM, DIM, FOG, LAUREL, R_INNER};

thread_local! {
    /// For pictures: "What was wrong?" open under this answer, and the
    /// learning section first on About.
    pub static PIN: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
    pub static ABOUT_FIRST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// An in-line action in ink, underlined while pointed at or focused (the
/// accent colour stays for what needs the person).
pub fn soft_link(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let r = ui.add(egui::Label::new(RichText::new(label).color(CREAM()).size(crate::theme::ts(13.5)).underline()).sense(egui::Sense::click()).selectable(false).extend());
    crate::widgets::named(ui, &r, egui::WidgetType::Button, label, None);
    if r.has_focus() {
        ui.painter().rect_stroke(r.rect.expand(2.0), egui::Rounding::same(3.0), Stroke::new(1.5_f32, CREAM()));
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn open_id(place: Place, msg: u64) -> egui::Id {
    egui::Id::new(("why_open", place, msg))
}

/// Thumbs on an agent's answer, at the bottom right of its row. They show
/// while the row is pointed at or a thumb has focus (Tab reaches them
/// always); a chosen thumb stays, quietly. The same thumb again takes it
/// back. Down opens "What was wrong?" under the row.
pub fn has_thumbs(app: &App, place: Place, msg: u64) -> bool {
    app.learn.on && app.author_of(place, msg).is_some()
}

/// Whether one of the answer's thumbs is chosen (it then stays in view).
pub fn thumb_chosen(app: &App, place: Place, msg: u64) -> bool {
    app.learn.thumb(place, msg).is_some()
}

/// The two thumbs, up then down, from `at` (the top left of the answer's
/// action row), each `s` square. Drawn while `near`; a chosen one always.
pub fn thumbs_at(ui: &mut egui::Ui, app: &mut App, place: Place, msg: u64, at: egui::Pos2, s: f32, near: bool) {
    let chosen = app.learn.thumb(place, msg).map(|t| t.up);
    let mut hit: Option<bool> = None;
    for (k, up) in [(0usize, true), (1, false)] {
        let r = egui::Rect::from_min_size(egui::pos2(at.x + k as f32 * (s + 4.0), at.y), Vec2::splat(s));
        let id = egui::Id::new(("thumb", place, msg, up));
        let resp = ui.interact(r, id, egui::Sense::click());
        let on = chosen == Some(up);
        let label = match (up, on) {
            (true, false) => "Good answer",
            (true, true) => "Good answer (chosen; press again to take it back)",
            (false, false) => "Not right",
            (false, true) => "Not right (chosen; press again to take it back)",
        };
        crate::widgets::named(ui, &resp, egui::WidgetType::Button, label, Some(on));
        let shown = near || resp.has_focus() || on;
        if shown {
            let live = near || resp.has_focus();
            let fill = if resp.hovered() || resp.has_focus() { BG_CARD_HI() } else if live { BG_DEEP() } else { Color32::TRANSPARENT };
            ui.painter().rect_filled(r, egui::Rounding::same(R_INNER), fill);
            if resp.has_focus() {
                ui.painter().rect_stroke(r, egui::Rounding::same(R_INNER), Stroke::new(1.5_f32, CREAM()));
            }
            let ink = if on { CREAM() } else if live { FOG() } else { DIM() };
            draw(ui.painter(), r.shrink(s * 0.18), if up { Icon::ThumbUp } else { Icon::ThumbDown }, ink, if on { 1.1 } else { 0.85 });
            let resp = resp.on_hover_text(if up { "Good answer" } else { "Not right: say what was wrong" }).on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.clicked() {
                hit = Some(up);
            }
        } else if resp.clicked() {
            hit = Some(up);
        }
    }
    if let Some(up) = hit {
        let was = app.learn.thumb(place, msg).map(|t| t.up);
        app.thumb(place, msg, up);
        let open = !up && was != Some(false);
        ui.ctx().data_mut(|d| d.insert_temp(open_id(place, msg), open));
        app.say(match (up, was == Some(up)) {
            (_, true) => "Taken back",
            (true, false) => "Marked as a good answer",
            (false, false) => "Marked as not right",
        });
    }
}

/// "What was wrong?" under an answer marked not right: a few quick reasons,
/// a line of the person's own, and Tell it or Try again. Nothing is learned
/// from a thumb with neither a reason nor a note.
pub fn why_panel(ui: &mut egui::Ui, app: &mut App, place: Place, msg: u64) {
    let id = open_id(place, msg);
    if PIN.with(|p| p.get()) == Some(msg) {
        ui.ctx().data_mut(|d| d.insert_temp(id, true));
    }
    if !ui.ctx().data(|d| d.get_temp::<bool>(id)).unwrap_or(false) {
        return;
    }
    if !app.learn.thumb(place, msg).is_some_and(|t| !t.up) {
        ui.ctx().data_mut(|d| d.remove::<bool>(id));
        return;
    }
    let name = app.author_of(place, msg).and_then(|a| app.agent_by_id(a)).map(|a| a.name.clone()).unwrap_or_default();
    let rid = id.with("reason");
    let nid = id.with("note");
    let mut reason: Option<Reason> = ui.ctx().data(|d| d.get_temp::<Option<Reason>>(rid)).flatten();
    let mut note: String = ui.ctx().data(|d| d.get_temp::<String>(nid)).unwrap_or_default();
    let mut act: Option<bool> = None;
    let mut close = false;
    ui.add_space(2.0);
    egui::Frame::none()
        .fill(BG_PANEL())
        .rounding(egui::Rounding::same(R_INNER))
        .stroke(Stroke::new(0.8_f32, BG_LINE()))
        .inner_margin(egui::Margin::symmetric(14.0, 10.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width().min(560.0));
            ui.label(RichText::new("What was wrong?").color(CREAM()).size(crate::theme::ts(14.5)).family(crate::theme::strong_family()));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for r in Reason::ALL {
                    if crate::widgets::chip_click(ui, None, r.label(), FOG(), reason == Some(r)) {
                        reason = if reason == Some(r) { None } else { Some(r) };
                    }
                }
            });
            ui.add_space(4.0);
            crate::widgets::add_named_text(
                ui,
                egui::TextEdit::singleline(&mut note).hint_text("In your words (optional)").desired_width(f32::INFINITY).char_limit(300),
                "What was wrong, in your words",
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                let some = reason.is_some() || !note.trim().is_empty();
                if ui.add_enabled(some, egui::Button::new(format!("Tell {name}"))).on_hover_text("It learns from this for next time").clicked() {
                    act = Some(false);
                }
                if ui.button("Try again").on_hover_text("Sends your request again, with what was wrong").clicked() {
                    act = Some(true);
                }
                if soft_link(ui, "Close").clicked() {
                    close = true;
                }
            });
            if reason.is_none() && note.trim().is_empty() {
                ui.label(RichText::new("Pick a reason or say what was wrong, so it has something to learn from.").color(DIM()).size(crate::theme::ts(12.0)));
            }
        });
    ui.add_space(4.0);
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) && ui.memory(|m| m.focused().is_none()) {
        close = true;
    }
    if let Some(again) = act {
        app.thumb_reason(place, msg, reason, &note, again);
        app.say(if again { "Sent again, with what was wrong" } else { "Thanks: it will learn from this" });
        close = true;
    }
    if close {
        ui.ctx().data_mut(|d| {
            d.remove::<bool>(id);
            d.remove::<Option<Reason>>(rid);
            d.remove::<String>(nid);
        });
    } else {
        ui.ctx().data_mut(|d| {
            d.insert_temp(rid, reason);
            d.insert_temp(nid, note);
        });
    }
}

/// The quiet chat line when a lesson is learned: the lesson, Keep and Undo.
pub fn row(ui: &mut egui::Ui, app: &mut App, m: &crate::model::Message) {
    let r = app.learn.rows.get(&m.id).cloned();
    let mut undo = false;
    let mut keep = false;
    ui.horizontal_wrapped(|ui| {
        ui.add_space(4.0);
        let (ir, _) = ui.allocate_exact_size(Vec2::splat(crate::theme::ts(14.0)), egui::Sense::hover());
        draw(ui.painter(), ir, Icon::Spark, LAUREL(), 0.8);
        ui.add(egui::Label::new(RichText::new(&m.text).color(FOG()).size(crate::theme::ts(13.0))).wrap());
        match &r {
            Some(r) if r.undone => {
                ui.label(RichText::new("undone").color(DIM()).size(crate::theme::ts(12.0)));
            }
            Some(r) => {
                let live = r.after.as_ref().and_then(|a| app.learn.lesson(a.id)).cloned();
                if let Some(l) = live {
                    if l.level < crate::lessons::STRONG && soft_link(ui, "Keep").on_hover_text("Yes, that's right: it grows stronger").clicked() {
                        keep = true;
                    }
                }
                if soft_link(ui, "Undo").clicked() {
                    undo = true;
                }
            }
            None => {}
        }
    });
    ui.add_space(4.0);
    if keep {
        if let Some(id) = r.as_ref().and_then(|r| r.after.as_ref()).map(|a| a.id) {
            app.confirm_lesson(id);
            app.say("Kept: the lesson grew stronger");
        }
    }
    if undo {
        app.undo_lesson_row(m.id);
    }
}

/// About > "What I've learned from you": every lesson with its strength in
/// words; edit, pause, delete, who it's for; and a skill offer once one has
/// proved itself.
pub fn about_list(ui: &mut egui::Ui, app: &mut App, idx: usize) {
    let Some(agent) = app.agents.get(idx).map(|a| a.id) else { return };
    if !app.learn.on {
        ui.label(RichText::new("Learning from your feedback is off (Settings, Agents' memory).").color(FOG()).size(crate::theme::ts(14.0)));
        return;
    }
    skill_offer(ui, app, agent);
    let list: Vec<crate::lessons::Lesson> = app.learn.of_agent(agent).into_iter().cloned().collect();
    if list.is_empty() {
        ui.add(
            egui::Label::new(
                RichText::new("Nothing yet. Mark an answer as not right and say why, or correct it in the chat (\u{201c}No, always\u{2026}\u{201d}), and what it learns shows here.")
                    .color(FOG())
                    .size(crate::theme::ts(14.0)),
            )
            .wrap(),
        );
    }
    let rooms: Vec<(u64, String)> = app.channels.iter().filter(|c| !c.archived && c.members.contains(&agent)).map(|c| (c.id, c.name.clone())).collect();
    for l in list {
        let eid = egui::Id::new(("lesson_edit", l.id));
        let editing: Option<(String, String)> = ui.ctx().data(|d| d.get_temp(eid));
        ui.add_space(6.0);
        egui::Frame::none().fill(BG_PANEL()).rounding(egui::Rounding::same(R_INNER)).inner_margin(egui::Margin::symmetric(12.0, 8.0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            match editing {
                Some((mut w, mut d)) => {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("When").color(FOG()).size(crate::theme::ts(14.0)));
                        crate::widgets::add_named_text(ui, egui::TextEdit::singleline(&mut w).desired_width(f32::INFINITY), "When");
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Do").color(FOG()).size(crate::theme::ts(14.0)));
                        crate::widgets::add_named_text(ui, egui::TextEdit::singleline(&mut d).desired_width(f32::INFINITY), "What to do");
                    });
                    let mut done = false;
                    ui.horizontal(|ui| {
                        if ui.button("Save").clicked() {
                            match app.edit_lesson(l.id, &w, &d) {
                                Ok(()) => done = true,
                                Err(e) => app.say(e),
                            }
                        }
                        if soft_link(ui, "Cancel").clicked() {
                            done = true;
                        }
                    });
                    ui.ctx().data_mut(|x| if done { x.remove::<(String, String)>(eid) } else { x.insert_temp(eid, (w, d)) });
                }
                None => {
                    ui.add(egui::Label::new(RichText::new(l.text()).color(if l.paused { DIM() } else { CREAM() }).size(crate::theme::ts(14.5))).wrap());
                    ui.horizontal_wrapped(|ui| {
                        let mut words = vec![l.strength().to_string()];
                        if l.paused {
                            words.push("paused".into());
                        }
                        words.push(match l.scope {
                            Scope::Agent(_) => "for this agent".into(),
                            Scope::All => "for every agent".into(),
                            Scope::Room(r) => format!("only in #{}", app.channels.iter().find(|c| c.id == r).map(|c| c.name.as_str()).unwrap_or("a room")),
                        });
                        if l.uses > 0 {
                            words.push(format!("used {} time{}", l.uses, if l.uses == 1 { "" } else { "s" }));
                        }
                        ui.label(RichText::new(words.join(" \u{00b7} ")).color(FOG()).size(crate::theme::ts(13.0)));
                        ui.add_space(6.0);
                        if l.level < crate::lessons::STRONG && soft_link(ui, "Right").on_hover_text("It grows stronger").clicked() {
                            app.confirm_lesson(l.id);
                        }
                        if soft_link(ui, "Edit").clicked() {
                            ui.ctx().data_mut(|x| x.insert_temp(eid, (l.when.clone(), l.action.clone())));
                        }
                        if soft_link(ui, if l.paused { "Use again" } else { "Pause" }).clicked() {
                            if let Some(x) = app.learn.lessons.iter_mut().find(|x| x.id == l.id) {
                                x.paused = !x.paused;
                            }
                        }
                        let cur = match l.scope {
                            Scope::Agent(_) => "This agent".to_string(),
                            Scope::All => "Every agent".to_string(),
                            Scope::Room(r) => format!("Only #{}", app.channels.iter().find(|c| c.id == r).map(|c| c.name.as_str()).unwrap_or("room")),
                        };
                        let mut scope = l.scope;
                        let c = egui::ComboBox::from_id_salt(("lesson_scope", l.id)).selected_text(cur).show_ui(ui, |ui| {
                            ui.selectable_value(&mut scope, Scope::Agent(l.agent), "This agent");
                            ui.selectable_value(&mut scope, Scope::All, "Every agent");
                            for (rid, rn) in &rooms {
                                ui.selectable_value(&mut scope, Scope::Room(*rid), format!("Only in #{rn}"));
                            }
                        });
                        crate::widgets::name_only(ui, &c.response, "Who this lesson is for");
                        if scope != l.scope {
                            if let Some(x) = app.learn.lessons.iter_mut().find(|x| x.id == l.id) {
                                x.scope = scope;
                            }
                        }
                        if soft_link(ui, "Delete").clicked() {
                            app.delete_lesson(l.id);
                            app.say("Lesson deleted");
                        }
                    });
                }
            }
        });
    }
    let skills: Vec<crate::lessons::Skill> = app.learn.skills.iter().filter(|s| s.agent == agent || s.scope == Scope::All).cloned().collect();
    if !skills.is_empty() {
        ui.add_space(10.0);
        ui.label(RichText::new("Rookery skills, from lessons and teaching").color(CREAM()).size(crate::theme::ts(15.0)).family(crate::theme::strong_family()));
        for s in skills {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&s.name).color(CREAM()).size(crate::theme::ts(14.0)));
                ui.label(RichText::new(&s.description).color(FOG()).size(crate::theme::ts(13.0)));
                for home in crate::skills::SkillHome::ALL {
                    if soft_link(ui, &format!("Share with {}", home.label())).on_hover_text("Copies it to that engine's own skills folder").clicked() {
                        match crate::skills::create(&s.name, &s.description, &s.body, &[home]) {
                            Ok(_) => app.say(format!("Shared with {}", home.label())),
                            Err(e) => app.say(e),
                        }
                    }
                }
                if soft_link(ui, "Delete").clicked() {
                    app.learn.skills.retain(|x| x.id != s.id);
                    crate::showme::set_careful(s.agent, app.careful_for(s.agent));
                }
            });
            if s.taught.is_some() {
                crate::showme_ui::taught_row(ui, app, s.id);
            }
        }
    }
}

/// A lesson that has proved itself, offered as a skill with a preview the
/// person can edit. Made only on their yes.
fn skill_offer(ui: &mut egui::Ui, app: &mut App, agent: u64) {
    let Some(l) = app.learn.skill_offer(agent).cloned() else { return };
    let did = egui::Id::new(("skill_draft", l.id));
    let mut draft: (String, String, String) = ui.ctx().data(|d| d.get_temp(did)).or_else(|| app.skill_draft(l.id)).unwrap_or_default();
    let mut act = 0;
    egui::Frame::none().fill(BG_PANEL()).rounding(egui::Rounding::same(R_INNER)).stroke(Stroke::new(1.0_f32, LAUREL())).inner_margin(egui::Margin::symmetric(14.0, 10.0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(egui::Label::new(RichText::new(format!("\u{201c}{}\u{201d} has proved itself. Make it a skill?", l.text())).color(CREAM()).size(crate::theme::ts(14.5))).wrap());
        ui.label(RichText::new("A skill is a short set of steps it reads whenever a job fits. You can change the words first.").color(FOG()).size(crate::theme::ts(13.0)));
        ui.add_space(4.0);
        crate::widgets::add_named_text(ui, egui::TextEdit::singleline(&mut draft.0).desired_width(f32::INFINITY).hint_text("Name"), "Skill name");
        crate::widgets::add_named_text(ui, egui::TextEdit::singleline(&mut draft.1).desired_width(f32::INFINITY).hint_text("When to use it"), "When to use it");
        crate::widgets::add_named_text(ui, egui::TextEdit::multiline(&mut draft.2).desired_rows(3).desired_width(f32::INFINITY), "The steps");
        ui.horizontal(|ui| {
            if ui.button("Make the skill").clicked() {
                act = 1;
            }
            if soft_link(ui, "Not now").clicked() {
                act = 2;
            }
        });
    });
    ui.add_space(6.0);
    match act {
        1 => match app.make_skill(l.id, &draft.0, &draft.1, &draft.2) {
            Ok(()) => ui.ctx().data_mut(|d| d.remove::<(String, String, String)>(did)),
            Err(e) => {
                app.say(e);
                ui.ctx().data_mut(|d| d.insert_temp(did, draft));
            }
        },
        2 => {
            app.decline_skill(l.id);
            ui.ctx().data_mut(|d| d.remove::<(String, String, String)>(did));
        }
        _ => ui.ctx().data_mut(|d| d.insert_temp(did, draft)),
    }
}
