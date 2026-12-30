// Rookery — the Changes card under an answer, and the review sheet.

use std::cell::RefCell;

use egui::{Align2, Color32, Pos2, RichText, Sense, Stroke, Ui, Vec2};

use crate::changes::{self, Kind, Row};
use crate::icons::Icon;
use crate::model::{App, Message, MsgKind, Speaker};
use crate::theme::*;
use crate::widgets::*;

/// The review sheet: which run, which file, and a pending "restore anyway?".
#[derive(Clone, Default)]
struct Sheet {
    agent: u64,
    run: u64,
    file: Option<String>,
    /// What waits on a yes (None: the whole run), and the files it would overwrite.
    confirm: Option<(Option<String>, Vec<String>)>,
}

thread_local! {
    static OPEN: RefCell<Option<Sheet>> = const { RefCell::new(None) };
    /// The same, for the changes beside an agent's chat.
    static SIDE: RefCell<Option<Sheet>> = const { RefCell::new(None) };
}

pub fn close() {
    OPEN.with(|o| *o.borrow_mut() = None);
    SIDE.with(|o| *o.borrow_mut() = None);
}

/// Where the changes are shown: over the window, or beside the chat.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    Sheet,
    Side,
}

/// Show a run from its card: beside the chat on its agent's page, else in
/// the sheet.
fn open_here(app: &mut App, s: Sheet) {
    if crate::workside::take(app, s.agent, s.run) {
        SIDE.with(|o| *o.borrow_mut() = Some(s));
    } else {
        OPEN.with(|o| *o.borrow_mut() = Some(s));
    }
}

/// Why this agent's files can't be put back now, if they can't.
fn busy(app: &App, agent: u64) -> Option<String> {
    let a = app.agent_by_id(agent)?;
    app.runs.contains_key(&agent).then(|| format!("{} is working. Undo is available when the job ends.", a.name))
}

pub fn open(agent: u64, run: u64, file: Option<String>) {
    OPEN.with(|o| *o.borrow_mut() = Some(Sheet { agent, run, file, confirm: None }));
}

fn kind_label(k: Kind) -> (&'static str, Color32) {
    match k {
        Kind::Added => ("new", LAUREL()),
        Kind::Modified => ("edited", AMBER()),
        Kind::Deleted => ("deleted", CORAL()),
    }
}

/// Undo a run, or put one file back; on a clash, ask first.
fn undo(app: &mut App, st: &mut Sheet, only: Option<String>, force: bool) {
    if let Some(why) = busy(app, st.agent) {
        app.say(why);
        return;
    }
    match changes::undo(st.agent, st.run, only.as_deref(), force) {
        Ok(n) => {
            st.confirm = None;
            app.say(match &only {
                Some(p) => format!("Restored {p}"),
                None => format!("Undid the run: {n} file{} put back", if n == 1 { "" } else { "s" }),
            });
        }
        Err(clash) if clash.is_empty() => app.say("That run's safety copy is no longer kept"),
        Err(clash) => st.confirm = Some((only, clash)),
    }
}

/// The card in a chat or a room.
pub fn card(ui: &mut Ui, app: &mut App, m: &Message) {
    let Some((agent, run)) = changes::parse_tag(&m.text) else { return };
    let who = app.agents.iter().find(|a| a.id == agent).map(|a| a.name.clone()).unwrap_or_else(|| m.who.clone());
    let Some(s) = changes::load(agent, run) else {
        ui.label(RichText::new(format!("{who} changed files here; that safety copy is no longer kept.")).color(FOG()).size(ts(11.5)));
        return;
    };
    let (plus, minus) = s.totals();
    card_frame_stroked(BG_CARD(), BG_LINE()).inner_margin(egui::Margin::symmetric(12.0, 10.0)).show(ui, |ui| {
        ui.set_width(ui.available_width().min(620.0));
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let n = s.files.len();
            ui.label(RichText::new(format!("{who} changed {n} file{}", if n == 1 { "" } else { "s" })).color(CREAM()).size(ts(12.5)).family(strong_family()).strong());
            ui.label(RichText::new(format!("+{plus}")).color(LAUREL()).size(ts(12.0)).family(egui::FontFamily::Monospace));
            ui.label(RichText::new(format!("\u{2212}{minus}")).color(CORAL()).size(ts(12.0)).family(egui::FontFamily::Monospace));
            if s.all_undone() {
                chip(ui, Some(Icon::Restore), "undone", FOG());
            }
        });
        crate::secondop::card_line(ui, app, agent, run);
        let shown = 6usize;
        for f in s.files.iter().take(shown) {
            let undone = s.undone.contains(&f.path);
            let r = ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (word, tint) = kind_label(f.kind);
                ui.add_sized([ts(11.0) * 4.6, ts(16.0)], egui::Label::new(RichText::new(word).color(tint).size(ts(10.5))));
                let path = RichText::new(&f.path).color(if undone { FOG() } else { CREAM() }).size(ts(11.5)).family(egui::FontFamily::Monospace);
                ui.add(egui::Label::new(if undone { path.strikethrough() } else { path }).truncate());
                if f.binary {
                    ui.label(RichText::new("binary").color(FOG()).size(ts(10.5)));
                } else {
                    ui.label(RichText::new(format!("+{} \u{2212}{}", f.added, f.removed)).color(FOG()).size(ts(10.5)).family(egui::FontFamily::Monospace));
                }
            });
            let hit = ui.interact(r.response.rect, egui::Id::new(("change_row", agent, run, &f.path)), Sense::click());
            named(ui, &hit, egui::WidgetType::Button, &format!("Review {}", f.path), None);
            if hit.hovered() {
                ui.painter().rect_stroke(r.response.rect.expand(2.0), R_INNER, Stroke::new(1.0_f32, BG_LINE()));
            }
            if hit.clicked() {
                open_here(app, Sheet { agent, run, file: Some(f.path.clone()), confirm: None });
            }
            hit.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
        if s.files.len() > shown {
            ui.label(RichText::new(format!("and {} more", s.files.len() - shown)).color(FOG()).size(ts(11.0)));
        }
        if !s.skipped.is_empty() {
            ui.label(RichText::new(format!("Not in the safety copy (rebuilt, not written): {}", s.skipped.join(", "))).color(FOG()).size(ts(10.5)));
        }
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            if action(ui, Icon::Viewfinder, "Review changes", IRIS(), true).clicked() {
                open_here(app, Sheet { agent, run, file: s.files.first().map(|f| f.path.clone()), confirm: None });
            }
            if !s.all_undone() && action(ui, Icon::Restore, "Undo this run", AMBER(), true).clicked() {
                let mut st = Sheet { agent, run, ..Default::default() };
                undo(app, &mut st, None, false);
                if st.confirm.is_some() {
                    open_here(app, st);
                }
            }
        });
    });
}

/// Post the card for a run that changed files, in its chat or its room.
impl App {
    pub fn changes_done(&mut self, agent_id: u64, room: Option<u64>) {
        let run = self.changes_card(agent_id, room);
        let q = self.agents.iter_mut().find(|a| a.id == agent_id).and_then(|a| a.queue.iter_mut().find(|q| q.state == crate::model::QueueState::Running));
        let mut runs = q.map(|q| std::mem::take(&mut q.parts)).unwrap_or_default();
        runs.extend(run);
        if !runs.is_empty() {
            self.review_changes(agent_id, room, &runs);
        }
    }

    /// A run stopped partway and its job goes on later: its changes are
    /// shown now, and reviewed with the rest when the job ends.
    pub fn changes_so_far(&mut self, agent_id: u64, room: Option<u64>, qid: u64) {
        let Some(run) = self.changes_card(agent_id, room) else { return };
        if let Some(q) = self.agents.iter_mut().find(|a| a.id == agent_id).and_then(|a| a.queue.iter_mut().find(|q| q.id == qid)) {
            q.parts.push(run);
        }
    }

    /// The card for a run that ended, when it changed anything.
    fn changes_card(&mut self, agent_id: u64, room: Option<u64>) -> Option<u64> {
        let s = changes::finish(agent_id)?;
        let i = self.agents.iter().position(|a| a.id == agent_id)?;
        // a project keeps its own list of what each step changed
        if let Some(p) = room.and_then(|id| self.projects.get_mut(id)) {
            p.changed(agent_id, s.run);
            return None;
        }
        let tag = changes::tag(agent_id, s.run);
        match room.and_then(|cid| self.channels.iter().position(|c| c.id == cid)) {
            Some(ci) => {
                self.seed_counter += 1;
                let id = self.seed_counter;
                let time = self.now_label();
                let who = self.agents[i].name.clone();
                self.channels[ci].messages.push(Message { id, speaker: Speaker::System, who, text: tag, kind: MsgKind::Changes, time, delivered: true, attachments: Vec::new() });
            }
            None => {
                self.push_engine_message(i, Speaker::System, MsgKind::Changes, tag);
                self.house.side.arrived(agent_id, s.run);
            }
        }
        Some(s.run)
    }
}

// ------------------------------------------------------------------ the sheet

pub fn sheet(ctx: &egui::Context, app: &mut App) {
    let Some(mut st) = OPEN.with(|o| o.borrow().clone()) else { return };
    let Some(s) = changes::load(st.agent, st.run) else {
        OPEN.with(|o| *o.borrow_mut() = None);
        return;
    };
    let mut shut = false;
    egui::Area::new(egui::Id::new("changes_dim")).sense(BLOCK).order(egui::Order::Middle).fixed_pos(Pos2::ZERO).show(ctx, |ui| {
        let screen = ctx.screen_rect();
        let r = ui.allocate_rect(screen, BLOCK);
        ui.painter().rect_filled(screen, 0.0, crate::theme::scrim());
        if r.clicked() {
            shut = true;
        }
    });
    let screen = ctx.screen_rect();
    let size = Vec2::new((screen.width() - 80.0).clamp(420.0, 1080.0), (screen.height() - 90.0).max(300.0));
    egui::Area::new(egui::Id::new("changes_sheet")).sense(BLOCK).order(egui::Order::Foreground).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
        crate::theme::float_frame().show(ui, |ui| {
            ui.set_width(size.x - 48.0);
            ui.set_max_width(size.x - 48.0);
            ui.set_height(size.y - 40.0);
            ui.vertical(|ui| {
                shut |= view(ui, app, &mut st, &s, Place::Sheet);
            });
        });
    });
    let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    OPEN.with(|o| *o.borrow_mut() = if shut || esc { None } else { Some(st) });
}

/// The changes beside the chat, in the space given.
pub fn side(ui: &mut Ui, app: &mut App, agent: u64, run: u64) {
    let Some(s) = changes::load(agent, run) else { return };
    let mut st = SIDE.with(|o| o.borrow().clone()).filter(|st| (st.agent, st.run) == (agent, run)).unwrap_or(Sheet { agent, run, ..Default::default() });
    view(ui, app, &mut st, &s, Place::Side);
    SIDE.with(|o| *o.borrow_mut() = Some(st));
}

/// One run's changes: the files, the diff, and the ways to put them back.
/// True when "close" was pressed.
fn view(ui: &mut Ui, app: &mut App, st: &mut Sheet, s: &changes::Summary, place: Place) -> bool {
    if st.file.as_ref().is_none_or(|f| !s.files.iter().any(|x| &x.path == f)) {
        st.file = s.files.first().map(|f| f.path.clone());
    }
    let who = app.agent_by_id(st.agent).map(|a| a.name.clone()).unwrap_or_default();
    let busy = busy(app, st.agent);
    let mut shut = false;
    let (plus, minus) = s.totals();
    let n = s.files.len();
    let sums = format!("{n} file{}  +{plus} \u{2212}{minus}", if n == 1 { "" } else { "s" });
    if place == Place::Sheet {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("What {who} changed")).color(CREAM()).size(ts(26.0)).family(strong_family()));
            ui.label(RichText::new(&sums).color(FOG()).size(ts(12.0)));
        });
    } else {
        ui.label(RichText::new(&sums).color(FOG()).size(ts(12.0)));
    }
    ui.add(egui::Label::new(RichText::new(tilde(&s.folder)).color(FOG()).size(ts(11.0)).family(egui::FontFamily::Monospace)).truncate()).on_hover_text(tilde(&s.folder));
    ui.add_space(6.0);
    if let Some((what, clash)) = st.confirm.clone() {
        crate::widgets::needs_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(RichText::new(format!(
                "{} changed again after this run, by a later run or by you. Restoring would overwrite that newer version. Rookery keeps a copy of it with this run's safety copy.",
                clash.join(", ")
            )).color(CREAM()).size(ts(12.0))).wrap());
            ui.horizontal(|ui| {
                if action(ui, Icon::Restore, "Restore anyway", CORAL(), true).clicked() {
                    undo(app, st, what.clone(), true);
                }
                if quiet(ui, "keep the newer version").clicked() {
                    st.confirm = None;
                }
            });
        });
        ui.add_space(6.0);
    }
    // the foot is measured, so its words never run off the bottom
    let foot_key = egui::Id::new(("changes_foot", place == Place::Side));
    let foot = ui.data(|d| d.get_temp::<f32>(foot_key)).unwrap_or(ts(13.0) * 2.6);
    let body_h = (ui.available_height() - foot - 8.0).max(120.0);
    if ui.available_width() < NARROW {
        // no room for a list beside the diff: the files are a menu above it
        file_menu(ui, st, s);
        let h = (ui.available_height() - foot - 8.0).max(100.0);
        diff_pane(ui, app, st, s, h, busy.is_some());
    } else {
        let list_w = (ui.available_width() * 0.3).clamp(170.0, 300.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(Vec2::new(list_w, body_h), egui::Layout::top_down(egui::Align::Min), |ui| file_list(ui, st, s, list_w, body_h));
            ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), body_h), egui::Layout::top_down(egui::Align::Min), |ui| diff_pane(ui, app, st, s, body_h, busy.is_some()));
        });
    }
    ui.add_space(8.0);
    let top = ui.cursor().top();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        if !s.all_undone() && busy.is_none() {
            // beside the chat, Send is the page's main button: this one is quiet
            let pressed = match place {
                Place::Sheet => crate::creator::primary_button(ui, "Undo this run", true).clicked(),
                Place::Side => action(ui, Icon::Restore, "Undo this run", AMBER(), true).clicked(),
            };
            if pressed {
                undo(app, st, None, false);
            }
        }
        if place == Place::Sheet && quiet(ui, "close").clicked() {
            shut = true;
        }
        let words = match &busy {
            Some(why) => why.clone(),
            None if s.all_undone() => "This run was undone.".to_string(),
            None => "Undo puts every file back as it was before this run. Files it added are removed; what's replaced is kept in the safety copy.".to_string(),
        };
        ui.add(egui::Label::new(RichText::new(words).color(FOG()).size(ts(11.0))).wrap());
    });
    if s.git_moved {
        ui.add(egui::Label::new(RichText::new("Git's history moved during this run too (a commit or a branch change). Undo doesn't touch that.").color(CREAM()).size(ts(11.0))).wrap());
    }
    let used = ui.min_rect().bottom() - top;
    if (used - foot).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(foot_key, used));
        ui.ctx().request_discard("the changes' foot was measured");
    }
    shut
}

/// Under this width the files are a menu above the diff.
const NARROW: f32 = 640.0;

/// "+2 −1", or what else there is to say about a file.
fn file_note(s: &changes::Summary, f: &changes::FileChange) -> String {
    if s.undone.contains(&f.path) {
        "restored".into()
    } else if f.binary {
        "binary".into()
    } else {
        format!("+{} \u{2212}{}", f.added, f.removed)
    }
}

fn file_menu(ui: &mut Ui, st: &mut Sheet, s: &changes::Summary) {
    let line = |f: &changes::FileChange| format!("{}   {} {}", f.path, kind_label(f.kind).0, file_note(s, f));
    let now = s.files.iter().find(|f| st.file.as_deref() == Some(f.path.as_str())).map(line).unwrap_or_default();
    let w = ui.available_width();
    let c = egui::ComboBox::from_id_salt(("changes_menu", s.agent, s.run)).width(w).truncate().selected_text(RichText::new(now).color(CREAM()).size(ts(12.0))).show_ui(ui, |ui| {
        for f in &s.files {
            if ui.selectable_label(st.file.as_deref() == Some(f.path.as_str()), line(f)).clicked() {
                st.file = Some(f.path.clone());
                st.confirm = None;
            }
        }
    });
    name_only(ui, &c.response, "Changed file to show");
    ui.add_space(6.0);
}

fn file_list(ui: &mut Ui, st: &mut Sheet, s: &changes::Summary, w: f32, h: f32) {
    egui::ScrollArea::vertical().id_salt("changes_files").max_height(h).auto_shrink([false, false]).show(ui, |ui| {
        ui.set_width(w - 8.0);
        for f in &s.files {
            let on = st.file.as_deref() == Some(f.path.as_str());
            let (word, tint) = kind_label(f.kind);
            let r = egui::Frame::none().fill(if on { BG_CARD_HI() } else { Color32::TRANSPARENT }).rounding(R_INNER).inner_margin(egui::Margin::symmetric(8.0, 5.0)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(egui::Label::new(RichText::new(&f.path).color(CREAM()).size(ts(11.5)).family(egui::FontFamily::Monospace)).truncate());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(word).color(tint).size(ts(10.5)));
                    ui.label(RichText::new(file_note(s, f)).color(FOG()).size(ts(10.5)));
                });
            });
            let hit = ui.interact(r.response.rect, egui::Id::new(("changes_pick", &f.path)), Sense::click());
            named(ui, &hit, egui::WidgetType::SelectableLabel, &f.path, Some(on));
            if hit.clicked() {
                st.file = Some(f.path.clone());
                st.confirm = None;
            }
        }
    });
}

fn diff_pane(ui: &mut Ui, app: &mut App, st: &mut Sheet, s: &changes::Summary, h: f32, busy: bool) {
    egui::Frame::none().fill(BG_DEEP()).rounding(R_INNER).inner_margin(egui::Margin::same(8.0)).show(ui, |ui| {
        ui.set_min_size(Vec2::new(ui.available_width(), h - 16.0));
        ui.set_max_height(h - 16.0);
        let Some(path) = st.file.clone() else { return };
        let rows = changes::file_diff(s, &path);
        ui.horizontal(|ui| {
            // the buttons first, so a long path is cut before it reaches them
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !busy && !s.undone.contains(&path) && action(ui, Icon::Restore, "Restore this file", AMBER(), true).clicked() {
                    undo(app, st, Some(path.clone()), false);
                }
                if let Some(rows) = &rows {
                    let b = action(ui, Icon::Copy, "Copy diff", AMBER(), !rows.is_empty());
                    if b.clicked() {
                        crate::widgets::copy_noted(ui.ctx(), diff_text(&path, rows), b.rect.left_top());
                    }
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new(&path).color(CREAM()).size(ts(12.0)).family(egui::FontFamily::Monospace)).truncate()).on_hover_text(&path);
                });
            });
        });
        ui.add_space(4.0);
        egui::ScrollArea::both().id_salt(("changes_diff", &path)).auto_shrink([false, false]).show(ui, |ui| match rows {
            None => {
                ui.label(RichText::new("A binary file (a picture, an archive\u{2026}): it changed, but there are no lines to show.").color(FOG()).size(ts(12.0)));
            }
            Some(rows) if rows.is_empty() => {
                ui.label(RichText::new("An empty file.").color(FOG()).size(ts(12.0)));
            }
            Some(rows) => diff_rows(ui, &rows),
        });
    });
}

/// "~/work/quill" rather than the whole home path.
pub fn tilde(p: &str) -> String {
    match std::env::var("HOME") {
        Ok(h) if !h.is_empty() && p.starts_with(&h) => format!("~{}", &p[h.len()..]),
        _ => p.to_string(),
    }
}

/// A file's changes as a unified diff, for "Copy diff".
pub fn diff_text(path: &str, rows: &[Row]) -> String {
    let mut out = format!("--- a/{path}\n+++ b/{path}\n");
    for r in rows {
        match r {
            Row::Hunk(t) => out.push_str(&format!("{t}\n")),
            Row::Same(_, t) => out.push_str(&format!(" {t}\n")),
            Row::Add(_, t) => out.push_str(&format!("+{t}\n")),
            Row::Del(_, t) => out.push_str(&format!("-{t}\n")),
        }
    }
    out
}

fn diff_rows(ui: &mut Ui, rows: &[Row]) {
    ui.spacing_mut().item_spacing.y = 0.0;
    let font = mono(12.0);
    let w = ui.available_width().max(400.0);
    let (letter, line) = ui.fonts(|f| (f.glyph_width(&font, 'm'), f.row_height(&font)));
    let h = line.max(ts(12.0) * 1.35);
    for r in rows {
        let (num, mark, text, bg, fg) = match r {
            Row::Hunk(t) => (String::new(), "", t.clone(), Color32::TRANSPARENT, IRIS()),
            Row::Same(n, t) => (n.to_string(), " ", t.clone(), Color32::TRANSPARENT, FOG()),
            Row::Add(n, t) => (n.to_string(), "+", t.clone(), rgba(LAUREL().r(), LAUREL().g(), LAUREL().b(), 30), CREAM()),
            Row::Del(n, t) => (n.to_string(), "\u{2212}", t.clone(), rgba(CORAL().r(), CORAL().g(), CORAL().b(), 30), CREAM()),
        };
        // every row the same height, and only those in sight laid out, so a
        // long file scrolls as easily as a short one
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w.max((text.chars().count() + 2) as f32 * letter + 60.0), h), Sense::hover());
        if !ui.is_rect_visible(rect) {
            continue;
        }
        let g = ui.painter().layout_no_wrap(format!("{mark} {text}"), font.clone(), fg);
        if bg != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, 0.0, bg);
        }
        ui.painter().text(rect.left_center() + Vec2::new(4.0, 0.0), Align2::LEFT_CENTER, num, font.clone(), FOG());
        ui.painter().galley(Pos2::new(rect.left() + 44.0, rect.center().y - g.size().y / 2.0), g, fg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_put_back_under_a_working_agent() {
        let base = std::env::temp_dir().join(format!("rookery-changes-busy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let folder = base.join("work");
        std::fs::create_dir_all(folder.join(".git/logs")).unwrap();
        std::fs::write(folder.join(".git/logs/HEAD"), "one\n").unwrap();
        std::fs::write(folder.join("a.txt"), "a\n").unwrap();
        changes::set_root(base.join("snapshots"));
        let mut app = App::demo();
        let id = app.agents[0].id;
        changes::begin(id, 1, &folder, 20);
        std::fs::write(folder.join("a.txt"), "b\n").unwrap();
        std::fs::write(folder.join(".git/logs/HEAD"), "one\ntwo\n").unwrap();
        app.changes_done(id, None);
        assert!(changes::load(id, 1).unwrap().git_moved, "the commit is noticed");

        let mut st = Sheet { agent: id, run: 1, ..Default::default() };
        app.runs.insert(id, (crate::engines::Run::scripted_open(vec![]), 0));
        undo(&mut app, &mut st, None, false);
        assert_eq!(std::fs::read_to_string(folder.join("a.txt")).unwrap(), "b\n", "left alone while it works");
        app.runs.remove(&id);
        undo(&mut app, &mut st, None, false);
        assert_eq!(std::fs::read_to_string(folder.join("a.txt")).unwrap(), "a\n");

        // no commit: nothing said about git
        changes::begin(id, 2, &folder, 20);
        std::fs::write(folder.join("a.txt"), "c\n").unwrap();
        app.changes_done(id, None);
        assert!(!changes::load(id, 2).unwrap().git_moved);
    }

    #[test]
    fn each_run_that_changes_files_gets_its_card_in_its_chat_or_its_room() {
        let base = std::env::temp_dir().join(format!("rookery-changes-ui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let folder = base.join("work");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("a.txt"), "a\n").unwrap();
        changes::set_root(base.join("snapshots"));
        let mut app = App::demo();
        let (quill, wren) = (app.agents[0].id, app.agents[1].id);
        let room = app.channels[0].id;

        changes::begin(quill, 1, &folder, 20);
        std::fs::write(folder.join("a.txt"), "b\n").unwrap();
        app.changes_done(quill, None);
        let m = app.agents[0].messages.last().unwrap();
        assert!(m.kind == MsgKind::Changes && changes::parse_tag(&m.text) == Some((quill, 1)));

        // in a room, each member's run gets its own card there
        let before = app.channels[0].messages.len();
        changes::begin(quill, 2, &folder, 20);
        std::fs::write(folder.join("q.txt"), "q\n").unwrap();
        app.changes_done(quill, Some(room));
        changes::begin(wren, 3, &folder, 20);
        std::fs::write(folder.join("w.txt"), "w\n").unwrap();
        app.changes_done(wren, Some(room));
        let cards: Vec<&Message> = app.channels[0].messages[before..].iter().filter(|m| m.kind == MsgKind::Changes).collect();
        assert_eq!(cards.len(), 2);
        assert_eq!(changes::load(wren, 3).unwrap().files.len(), 1, "Wren's card shows only Wren's run");

        // nothing changed: no card
        let n = app.agents[0].messages.len();
        changes::begin(quill, 4, &folder, 20);
        app.changes_done(quill, None);
        assert_eq!(app.agents[0].messages.len(), n);
    }
}
