// Rookery — teaching by showing, on screen.
//
// "Teach a task" on an agent's page and on the Browser page opens a short
// form (what the result should be, where to start). While Rookery records,
// a bar across the top of every screen says so, with the time, Pause, Stop
// and Discard, and the agent's bird wears a red "recording" sign. After
// that, one sheet carries the rest: the steps to look over (each can be
// changed or removed), the button that has the agent draft from them, the
// draft to edit and approve, the safety check, and "Try it once" side by
// side with the taught steps.

use egui::{Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};

use crate::icons::Icon;
use crate::model::App;
use crate::showme::{Phase, StepKind};
use crate::theme::*;
use crate::widgets::*;

#[derive(Default)]
struct View {
    /// The form before recording: (agent, goal, start address).
    setup: Option<(u64, String, String)>,
    /// The sheet is open (the teaching itself stays when it's closed).
    open: bool,
    /// The step being changed: its id and the words in the box.
    editing: Option<(u64, String)>,
    example: String,
    /// "Show it again": (skill, from, to, start address), 1-based in the boxes.
    redo: Option<(u64, String, String, String)>,
}

thread_local! {
    static VIEW: std::cell::RefCell<View> = std::cell::RefCell::new(View::default());
}

/// Start the "Teach a task" form for an agent.
pub fn open_setup(agent: u64) {
    VIEW.with(|v| v.borrow_mut().setup = Some((agent, String::new(), String::new())));
}

pub fn open_sheet() {
    VIEW.with(|v| v.borrow_mut().open = true);
}

fn fog(ui: &mut egui::Ui, t: &str) {
    ui.add(egui::Label::new(RichText::new(t).color(FOG()).size(ts(14.0))).wrap());
}

fn ink(ui: &mut egui::Ui, t: &str) {
    ui.add(egui::Label::new(RichText::new(t).color(CREAM()).size(ts(15.0))).wrap());
}

fn heading(ui: &mut egui::Ui, t: &str) {
    ui.add(egui::Label::new(RichText::new(t).color(CREAM()).size(ts(22.0)).family(strong_family())).wrap());
}

fn clock(d: std::time::Duration) -> String {
    let s = d.as_secs();
    format!("{}:{:02}", s / 60, s % 60)
}

/// The recording red: needs-you orange is for asking; this is a different
/// truth (something is watching), so it has its own colour.
pub fn rec_red() -> Color32 {
    pick_pair((232, 72, 62), (196, 40, 32))
}

fn pick_pair(dark: (u8, u8, u8), light: (u8, u8, u8)) -> Color32 {
    let (r, g, b) = if is_dark() { dark } else { light };
    Color32::from_rgb(r, g, b)
}

// ------------------------------------------------------------------ the bar

/// Across the top of every screen while recording: unmistakable, and the
/// way to pause, stop or throw it away from anywhere.
pub fn recording_bar(ctx: &egui::Context, app: &mut App) {
    let Some(t) = app.teaching.as_ref() else { return };
    let live = matches!(t.phase, Phase::Opening | Phase::Recording | Phase::Paused);
    let waiting = !live && !VIEW.with(|v| v.borrow().open);
    if !live && !waiting {
        return;
    }
    let name = app.agent_by_id(t.agent).map(|a| a.name.clone()).unwrap_or_default();
    let (phase, d, warned, steps) = (t.phase, t.recorded(), t.warned, t.steps.len());
    let fill = if live { rec_red() } else { BG_CARD() };
    let mut act = None;
    egui::TopBottomPanel::top("recording").show_separator_line(false).frame(egui::Frame::none().fill(fill).inner_margin(egui::Margin::symmetric(24.0, 10.0))).show(ctx, |ui| {
        let white = Color32::WHITE;
        let labels: Vec<&str> = if live {
            let mut l = vec!["Discard"];
            if phase != Phase::Opening {
                l.push("Stop");
            }
            match phase {
                Phase::Recording => l.push("Pause"),
                Phase::Paused => l.push("Go on"),
                _ => {}
            }
            l
        } else {
            vec!["Open"]
        };
        // the buttons keep their room; the words wrap in the rest
        let buttons: f32 = labels.iter().map(|l| ui.painter().layout_no_wrap(l.to_string(), text_font(15.0), white).size().x + 28.0 + 16.0).sum();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
            if live {
                let beat = if app.calm_now() || phase != Phase::Recording { 1.0 } else { 0.55 + 0.45 * ((ui.input(|i| i.time) * 3.0).sin() as f32).abs() };
                ui.painter().circle_filled(r.center(), 7.0, white.gamma_multiply(beat));
                if phase == Phase::Recording && !app.calm_now() {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
                } else {
                    ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
                }
            } else {
                crate::icons::draw(ui.painter(), r, Icon::Quill, AMBER(), 0.9);
            }
            let words = if live {
                let mut w = match phase {
                    Phase::Opening => format!("Opening {name}'s browser to record\u{2026}"),
                    Phase::Paused => format!("Recording paused \u{00b7} {name}'s browser \u{00b7} {} of 10:00", clock(d)),
                    _ => format!("Recording what you do in {name}'s browser \u{00b7} {} of 10:00 \u{00b7} {steps} step{}", clock(d), if steps == 1 { "" } else { "s" }),
                };
                if warned && phase == Phase::Recording {
                    w.push_str(&format!(" \u{00b7} stops by itself in {}", clock(crate::showme::LIMIT.saturating_sub(d))));
                }
                w
            } else {
                match phase {
                    Phase::Drafting => format!("{name} is drafting the skill you showed it"),
                    Phase::Trying => format!("{name} is trying the skill once: each step asks you"),
                    _ => format!("Teaching {name}: it waits for you"),
                }
            };
            let room = (ui.available_width() - buttons).max(120.0);
            ui.allocate_ui(Vec2::new(room, 0.0), |ui| {
                let t = RichText::new(words).size(ts(15.0));
                let t = if live { t.color(white).family(strong_family()) } else { t.color(CREAM()) };
                ui.add(egui::Label::new(t).wrap());
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                for label in labels {
                    if !live {
                        if crate::widgets::link(ui, label).clicked() {
                            act = Some("open");
                        }
                        continue;
                    }
                    let g = ui.painter().layout_no_wrap(label.to_string(), text_font(15.0), white);
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(g.size().x + 28.0, 44.0), Sense::click());
                    let p = ui.painter();
                    p.rect_stroke(r, 22.0, Stroke::new(if resp.hovered() || resp.has_focus() { 2.0_f32 } else { 1.2 }, white));
                    p.galley(Pos2::new(r.center().x - g.size().x / 2.0, r.center().y - g.size().y / 2.0), g, white);
                    named(ui, &resp, egui::WidgetType::Button, label, None);
                    if resp.clicked() {
                        act = Some(match label {
                            "Discard" => "discard",
                            "Stop" => "stop",
                            "Pause" => "pause",
                            _ => "resume",
                        });
                    }
                }
            });
        });
    });
    match act {
        Some("discard") => app.teach_discard(),
        Some("stop") => {
            app.teach_stop(None);
            open_sheet();
        }
        Some("pause") => app.teach_pause(true),
        Some("resume") => app.teach_pause(false),
        Some("open") => open_sheet(),
        _ => {}
    }
    // stopped by itself (10 minutes, a closed window): straight to the steps
    if app.teaching.as_ref().is_some_and(|t| t.phase == Phase::Review && t.ended.is_some()) && !VIEW.with(|v| v.borrow().open) && live {
        open_sheet();
    }
}

/// The red sign over a recording agent's bird, in the house.
pub fn bird_sign(ui: &egui::Ui, app: &App, agent: u64, bird: Rect) {
    let Some(t) = app.teaching.as_ref() else { return };
    if t.agent != agent || !matches!(t.phase, Phase::Recording | Phase::Paused | Phase::Opening) {
        return;
    }
    let word = if t.phase == Phase::Paused { "Paused" } else { "Recording" };
    let g = ui.painter().layout_no_wrap(word.to_string(), text_font(13.0), Color32::WHITE);
    let w = g.size().x + 30.0;
    // at its feet: clear of the room's name plate and of the room above
    let mut r = Rect::from_center_size(Pos2::new(bird.center().x, bird.bottom() - 14.0), Vec2::new(w, 24.0));
    // a bird by the house's edge: the sign stays inside what's shown
    let clip = ui.clip_rect().shrink(6.0);
    r = r.translate(Vec2::new((clip.left() - r.left()).max(0.0) + (clip.right() - r.right()).min(0.0), 0.0));
    let p = ui.painter();
    p.rect_filled(r, 12.0, rec_red());
    p.rect_stroke(r, 12.0, Stroke::new(1.5_f32, Color32::WHITE));
    p.circle_filled(Pos2::new(r.left() + 12.0, r.center().y), 4.0, Color32::WHITE);
    p.galley(Pos2::new(r.left() + 21.0, r.center().y - g.size().y / 2.0), g, Color32::WHITE);
}

// ------------------------------------------------------------------ the form

/// "Teach a task": what the result should be, where to start, and what
/// Rookery will and won't note. Drawn over the window when open.
pub fn setup(ctx: &egui::Context, app: &mut App) {
    let Some((agent, mut goal, mut start)) = VIEW.with(|v| v.borrow().setup.clone()) else { return };
    let name = app.agent_by_id(agent).map(|a| a.name.clone()).unwrap_or_default();
    let mut close = false;
    scrim(ctx, "teach_setup_dim");
    egui::Area::new(egui::Id::new("teach_setup")).sense(BLOCK).order(egui::Order::Foreground).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
        let w = (ctx.screen_rect().width() - 60.0).clamp(320.0, 620.0);
        float_frame().inner_margin(egui::Margin::same(26.0)).show(ui, |ui| {
            ui.set_width(w);
            ui.spacing_mut().item_spacing.y = 10.0;
            heading(ui, &format!("Teach {name} a task"));
            fog(ui, &format!("Do the task once in {name}'s own browser window. Rookery notes the steps: which page, what you click (by its name), what you type, choose, download or upload. Not the screen, and never passwords, codes or card numbers: those become \u{201c}sign in here\u{201d}."));
            ink(ui, "What should the result be?");
            add_named_text(ui, egui::TextEdit::multiline(&mut goal).font(text_font(15.0)).desired_rows(2).desired_width(w).hint_text("The March sales report, saved as a CSV in Downloads"), "What should the result be?");
            ink(ui, "Start at (optional)");
            add_named_text(ui, egui::TextEdit::singleline(&mut start).font(text_font(15.0)).desired_width(w).hint_text("https://\u{2026}"), "Start at");
            fog(ui, "Stops by itself after 10 minutes. Nothing leaves this Mac until you've seen the steps and pressed the button that has the agent draft from them.");
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                if crate::creator::primary_button(ui, "Start recording", !goal.trim().is_empty()).clicked() {
                    match app.teach_start(agent, &goal, &start) {
                        Ok(()) => close = true,
                        Err(e) => app.say(e),
                    }
                }
                if quiet(ui, "Cancel").clicked() {
                    close = true;
                }
            });
        });
    });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        close = true;
    }
    VIEW.with(|v| v.borrow_mut().setup = if close { None } else { Some((agent, goal, start)) });
}

fn scrim(ctx: &egui::Context, id: &str) {
    egui::Area::new(egui::Id::new(id)).sense(BLOCK).order(egui::Order::Middle).fixed_pos(Pos2::ZERO).show(ctx, |ui| {
        let screen = ctx.screen_rect();
        ui.allocate_rect(screen, BLOCK);
        ui.painter().rect_filled(screen, 0.0, scrim_color());
    });
}

fn scrim_color() -> Color32 {
    crate::theme::scrim()
}

// ------------------------------------------------------------------ the sheet

/// Everything after recording, in one sheet over the window.
pub fn sheet(ctx: &egui::Context, app: &mut App) {
    let redo = VIEW.with(|v| v.borrow().redo.clone());
    if redo.is_some() {
        redo_form(ctx, app);
        return;
    }
    let Some(t) = app.teaching.as_ref() else {
        VIEW.with(|v| v.borrow_mut().open = false);
        return;
    };
    if matches!(t.phase, Phase::Opening | Phase::Recording | Phase::Paused) || !VIEW.with(|v| v.borrow().open) {
        return;
    }
    scrim(ctx, "teach_sheet_dim");
    let screen = ctx.screen_rect();
    let w = (screen.width() - 60.0).clamp(320.0, 820.0);
    let h = (screen.height() - 60.0).max(300.0);
    egui::Area::new(egui::Id::new("teach_sheet")).sense(BLOCK).order(egui::Order::Foreground).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
        float_frame().inner_margin(egui::Margin::same(26.0)).show(ui, |ui| {
            ui.set_width(w);
            ui.set_height(h);
            egui::ScrollArea::vertical().id_salt("teach_sheet_scroll").auto_shrink([false, false]).show(ui, |ui| {
                follow_focus(ui);
                ui.spacing_mut().item_spacing.y = 10.0;
                body(ui, app);
            });
        });
    });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        VIEW.with(|v| v.borrow_mut().open = false);
    }
}

fn body(ui: &mut egui::Ui, app: &mut App) {
    let Some(t) = app.teaching.as_ref() else { return };
    let name = app.agent_by_id(t.agent).map(|a| a.name.clone()).unwrap_or_default();
    let provider = app.agent_by_id(t.agent).map(|a| a.provider.label().to_string()).unwrap_or_default();
    let phase = t.phase;
    ui.horizontal(|ui| {
        heading(ui, &format!("Teach {name}: {}", if t.from_job { "from a finished job" } else { "what you showed" }));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if quiet(ui, "Later").on_hover_text("Close this; the teaching waits for you").clicked() {
                VIEW.with(|v| v.borrow_mut().open = false);
            }
        });
    });
    if !t.goal.is_empty() {
        fog(ui, &format!("The result: {}", t.goal));
    }
    if let Some(e) = &t.ended {
        ui.add(egui::Label::new(RichText::new(e).color(AMBER()).size(ts(14.0))).wrap());
    }
    match phase {
        Phase::Review => review(ui, app, &name, &provider),
        Phase::Drafting => {
            ink(ui, &format!("{name} is writing the skill from your steps. It shows up here when it's done."));
            fog(ui, "You can close this meanwhile; the bar at the top brings it back.");
            ui.add_space(8.0);
            if quiet(ui, "Discard all of it").clicked() {
                app.teach_discard();
            }
        }
        Phase::Draft | Phase::Trying => draft(ui, app, &name),
        _ => {}
    }
}

fn review(ui: &mut egui::Ui, app: &mut App, name: &str, provider: &str) {
    let Some(t) = app.teaching.as_ref() else { return };
    let steps = t.steps.clone();
    let from_job = t.from_job;
    section_label(ui, &format!("{} step{}", steps.len(), if steps.len() == 1 { "" } else { "s" }));
    if steps.is_empty() {
        fog(ui, "No steps were noted. Discard this and record again, clicking and typing in the agent's own browser window.");
    }
    let editing = VIEW.with(|v| v.borrow().editing.clone());
    let mut remove = None;
    let mut save_edit: Option<(u64, String)> = None;
    let mut start_edit = None;
    for (k, s) in steps.iter().enumerate() {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.label(RichText::new(format!("{}", k + 1)).color(FOG()).size(ts(15.0)).family(strong_family()));
            let room = (ui.available_width() - ts(14.0) * 9.0).max(160.0);
            ui.vertical(|ui| {
                ui.set_width(room);
                match &editing {
                    Some((id, words)) if *id == s.id => {
                        let mut words = words.clone();
                        let label = if matches!(s.kind, StepKind::Type | StepKind::Choose) { "What it typed or chose" } else { "What the step says" };
                        let r = add_named_text(ui, egui::TextEdit::singleline(&mut words).font(text_font(15.0)).desired_width(room), label);
                        VIEW.with(|v| v.borrow_mut().editing = Some((s.id, words.clone())));
                        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            save_edit = Some((s.id, words));
                        }
                    }
                    _ => {
                        let color = if s.kind == StepKind::SignIn { AMBER() } else { CREAM() };
                        ui.add(egui::Label::new(RichText::new(s.line()).color(color).size(ts(15.0))).wrap());
                        if !s.page.is_empty() && s.kind != StepKind::Go {
                            ui.add(egui::Label::new(RichText::new(crate::model::shorten(&s.page, 90)).color(FOG()).size(ts(14.0))).truncate());
                        }
                    }
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                if quiet(ui, "Remove").clicked() {
                    remove = Some(s.id);
                }
                let is_editing = editing.as_ref().is_some_and(|(id, _)| *id == s.id);
                if s.kind != StepKind::SignIn {
                    if is_editing {
                        if quiet(ui, "Done").clicked() {
                            save_edit = editing.clone();
                        }
                    } else if quiet(ui, "Change").clicked() {
                        let words = if matches!(s.kind, StepKind::Type | StepKind::Choose) { s.value.clone() } else { s.line() };
                        start_edit = Some((s.id, words));
                    }
                }
            });
        });
        ui.painter().hline(ui.available_rect_before_wrap().x_range(), ui.cursor().top() - 4.0, Stroke::new(1.0_f32, BG_LINE()));
    }
    if let Some(id) = remove {
        app.teach_remove_step(id);
    }
    if let Some(e) = start_edit {
        VIEW.with(|v| v.borrow_mut().editing = Some(e));
    }
    if let Some((id, words)) = save_edit {
        let kind = steps.iter().find(|s| s.id == id).map(|s| s.kind);
        let r = if matches!(kind, Some(StepKind::Type | StepKind::Choose)) { app.teach_edit_step(id, None, Some(&words)) } else { app.teach_edit_step(id, Some(&words), None).map(|_| ()).and_then(|_| as_did(app, id)) };
        match r {
            Ok(()) => VIEW.with(|v| v.borrow_mut().editing = None),
            Err(e) => app.say(e),
        }
    }
    ui.add_space(8.0);
    // the one moment anything leaves the Mac, said where the button is
    crate::widgets::needs_frame().inner_margin(egui::Margin::symmetric(16.0, 12.0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ink(ui, &format!("Nothing has left this Mac yet. Pressing the button sends these steps{} to {name}'s model provider ({provider}) to write the skill.", if from_job { "" } else { ", page addresses and names included," }));
        fog(ui, "Change or remove any step first. The skill is saved only when you approve it, and the raw steps are deleted then, or when you discard them.");
    });
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        if crate::creator::primary_button(ui, &format!("Have {name} draft the skill"), !steps.is_empty()).clicked() {
            if let Err(e) = app.teach_ask_draft() {
                app.say(e);
            }
        }
        if quiet(ui, "Discard all of it").clicked() {
            app.teach_discard();
        }
    });
}

/// A changed step's words are what the agent sees for it.
fn as_did(app: &mut App, id: u64) -> Result<(), String> {
    if let Some(t) = app.teaching.as_mut() {
        if let Some(s) = t.steps.iter_mut().find(|s| s.id == id) {
            if s.kind != StepKind::Did && s.kind != StepKind::SignIn {
                s.kind = StepKind::Did;
            }
        }
    }
    Ok(())
}

fn lines_box(ui: &mut egui::Ui, label: &str, items: &mut Vec<String>, w: f32) -> bool {
    ink(ui, label);
    let mut text = items.join("\n");
    let r = add_named_text(ui, egui::TextEdit::multiline(&mut text).font(text_font(15.0)).desired_rows(items.len().clamp(1, 12)).desired_width(w), label);
    if r.changed() {
        *items = text.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
        return true;
    }
    false
}

fn line_box(ui: &mut egui::Ui, label: &str, text: &mut String, w: f32, many: bool) -> bool {
    ink(ui, label);
    let edit = if many { egui::TextEdit::multiline(text).desired_rows(2) } else { egui::TextEdit::singleline(text) };
    add_named_text(ui, edit.font(text_font(15.0)).desired_width(w), label).changed()
}

fn draft(ui: &mut egui::Ui, app: &mut App, name: &str) {
    let Some(t) = app.teaching.as_ref() else { return };
    let Some(mut d) = t.draft.clone() else { return };
    let (phase, scan, try_done, tried, steps_n) = (t.phase, t.scan.clone(), t.try_done, t.tried.clone(), t.steps.len());
    let w = ui.available_width().min(720.0);
    let mut changed = false;
    fog(ui, &format!("{name} drafted this from your {steps_n} step{}. Change anything; nothing is saved until you approve it.", if steps_n == 1 { "" } else { "s" }));
    changed |= line_box(ui, "Name", &mut d.name, w, false);
    changed |= line_box(ui, "When to use it", &mut d.when, w, true);
    changed |= lines_box(ui, "What it needs (one per line)", &mut d.needs, w);
    changed |= lines_box(ui, "Steps (one per line)", &mut d.steps, w);
    if !d.changes.is_empty() {
        ink(ui, "Values that may change");
        for (k, c) in d.changes.iter_mut().enumerate() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                ui.label(RichText::new(&c.question).color(CREAM()).size(ts(15.0)));
                for (label, val) in [("Yes, it changes", true), ("No, always this", false)] {
                    let on = c.changes == Some(val);
                    if chip_click(ui, None, label, AMBER(), on) {
                        c.changes = Some(val);
                        changed = true;
                    }
                    let _ = k;
                }
            });
        }
    }
    changed |= line_box(ui, "How to check the result", &mut d.check, w, true);
    changed |= line_box(ui, "When something is missing", &mut d.missing, w, true);
    changed |= lines_box(ui, "Ask first (one per line)", &mut d.ask_first, w);
    fog(ui, &format!("Always added: {} {}", crate::showme::ALWAYS_ASK, crate::showme::STOP_RULE));
    if changed {
        app.teach_set_draft(d.clone());
    }
    // the safety check, as for add-ons
    if let Some(r) = &scan {
        ui.add_space(4.0);
        section_label(ui, "safety check");
        let (color, word) = match r.verdict {
            crate::skillscan::Verdict::Fine => (LAUREL(), "Fine: no warning signs found."),
            crate::skillscan::Verdict::LookFirst => (AMBER(), "Look first:"),
            crate::skillscan::Verdict::DontAdd => (CORAL(), "Don't save it like this:"),
        };
        ui.label(RichText::new(word).color(color).size(ts(15.0)).family(strong_family()));
        for f in &r.findings {
            ui.add(egui::Label::new(RichText::new(format!("{} \u{2014} {}: {}", f.kind.label(), f.place, f.why)).color(CREAM()).size(ts(14.0))).wrap());
            ui.add(egui::Label::new(RichText::new(crate::skillscan::shown(&f.quote)).color(FOG()).size(ts(14.0))).wrap());
        }
        fog(ui, crate::skillscan::NOT_A_GUARANTEE);
    }
    // Try it once, side by side
    ui.add_space(6.0);
    section_label(ui, "try it once");
    if phase == Phase::Trying {
        ink(ui, &format!("{name} is trying it now. Each browser step asks you in its chat first; say no to stop it."));
        side_by_side(ui, &d.steps, &tried);
    } else {
        if try_done {
            let (ok, said) = crate::showme::compare(&d.steps, &tried);
            ui.add(egui::Label::new(RichText::new(if ok { "It went as taught." } else { "Where it differed:" }).color(if ok { LAUREL() } else { AMBER() }).size(ts(15.0)).family(strong_family())).wrap());
            if !ok {
                ink(ui, &said);
            }
            side_by_side(ui, &d.steps, &tried);
        } else {
            fog(ui, "Before saving, have it do the task once on a safe example, every browser step asking you first. If a site has changed or a step can't be found, it stops and asks.");
        }
        let mut ex = VIEW.with(|v| v.borrow().example.clone());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let bw = (w - ts(15.0) * 9.0).max(160.0);
            add_named_text(ui, egui::TextEdit::singleline(&mut ex).font(text_font(15.0)).desired_width(bw).hint_text("A safe example: a test month, a draft, a copy"), "Safe example");
            if action(ui, Icon::Play, if try_done { "Try again" } else { "Try it once" }, AMBER(), !ex.trim().is_empty()).clicked() {
                if let Err(e) = app.teach_try(&ex) {
                    app.say(e);
                }
            }
        });
        VIEW.with(|v| v.borrow_mut().example = ex);
    }
    ui.add_space(10.0);
    let blocked = scan.as_ref().is_some_and(|r| r.verdict == crate::skillscan::Verdict::DontAdd);
    let unanswered = d.changes.iter().any(|c| c.changes.is_none());
    if unanswered {
        fog(ui, "Answer each question about values that change, then you can save it.");
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        if crate::creator::primary_button(ui, "Approve and save", phase != Phase::Trying && !blocked && !unanswered).clicked() {
            match app.teach_save() {
                Ok(_) => VIEW.with(|v| v.borrow_mut().open = false),
                Err(e) => app.say(e),
            }
        }
        if quiet(ui, "Discard all of it").clicked() {
            app.teach_discard();
        }
    });
}

/// The taught steps on the left, what the try did on the right.
fn side_by_side(ui: &mut egui::Ui, steps: &[String], tried: &[crate::showme::Tried]) {
    let w = ui.available_width();
    let col = (w - 24.0) / 2.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 24.0;
        ui.allocate_ui(Vec2::new(col, 0.0), |ui| {
            ui.label(RichText::new("Taught").color(FOG()).size(ts(14.0)).family(strong_family()));
        });
        ui.allocate_ui(Vec2::new(col, 0.0), |ui| {
            ui.label(RichText::new("In the try").color(FOG()).size(ts(14.0)).family(strong_family()));
        });
    });
    for (k, s) in steps.iter().enumerate() {
        let did: Vec<&crate::showme::Tried> = tried.iter().filter(|t| t.step == Some(k)).collect();
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 24.0;
            ui.allocate_ui(Vec2::new(col, 0.0), |ui| {
                ui.set_width(col);
                ui.add(egui::Label::new(RichText::new(format!("{}. {s}", k + 1)).color(CREAM()).size(ts(14.0))).wrap());
            });
            ui.allocate_ui(Vec2::new(col, 0.0), |ui| {
                ui.set_width(col);
                if did.is_empty() {
                    ui.label(RichText::new("\u{2014}").color(FOG()).size(ts(14.0)));
                }
                for t in did {
                    let (c, mark) = match t.allowed {
                        Some(true) => (LAUREL(), "done"),
                        Some(false) => (CORAL(), "you stopped it"),
                        None => (AMBER(), "asking you"),
                    };
                    ui.add(egui::Label::new(RichText::new(format!("{} ({mark})", t.action)).color(c).size(ts(14.0))).wrap());
                }
            });
        });
    }
    for t in tried.iter().filter(|t| t.step.is_none()) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 24.0;
            ui.allocate_ui(Vec2::new(col, 0.0), |ui| {
                ui.set_width(col);
                ui.label(RichText::new("Not a taught step").color(AMBER()).size(ts(14.0)));
            });
            ui.allocate_ui(Vec2::new(col, 0.0), |ui| {
                ui.set_width(col);
                ui.add(egui::Label::new(RichText::new(&t.action).color(AMBER()).size(ts(14.0))).wrap());
            });
        });
    }
}

// ------------------------------------------------------------------ saved skills

/// Under a taught skill in the Skills list: its last try, Show it again,
/// versions, and running it as a routine or a workflow step.
pub fn taught_row(ui: &mut egui::Ui, app: &mut App, skill: u64) {
    let Some(s) = app.learn.skills.iter().find(|s| s.id == skill).cloned() else { return };
    let Some(x) = s.taught.clone() else { return };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        chip(ui, None, "Taught by showing", AMBER());
        if !x.tried.is_empty() {
            ui.label(RichText::new(if x.tried_ok { "Last try went as taught" } else { "Last try differed" }).color(if x.tried_ok { LAUREL() } else { AMBER() }).size(ts(14.0)));
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        if quiet(ui, "Show part of it again").clicked() {
            VIEW.with(|v| v.borrow_mut().redo = Some((skill, "1".into(), x.draft.steps.len().to_string(), String::new())));
        }
        if x.tried_ok {
            if quiet(ui, "Run it as a routine").clicked() {
                match app.taught_routine(skill) {
                    Ok(_) => app.say("Routine made, switched off: set when it runs in Routines"),
                    Err(e) => app.say(e),
                }
            }
            if quiet(ui, "Use it in a workflow").clicked() {
                match app.taught_workflow(skill) {
                    Ok(_) => app.say("Workflow made with one step that uses it, in Workflows"),
                    Err(e) => app.say(e),
                }
            }
        }
        if !x.versions.is_empty() {
            action_menu(ui, &format!("Versions ({})", x.versions.len()), CREAM(), |ui| {
                for (n, (when, d)) in x.versions.iter().enumerate().rev() {
                    if ui.button(RichText::new(format!("{when} \u{00b7} {} steps \u{00b7} put back", d.steps.len())).size(ts(14.0))).clicked() {
                        match app.restore_taught(skill, n) {
                            Ok(()) => app.say("That version is back; the one before is kept as a version"),
                            Err(e) => app.say(e),
                        }
                        ui.close_menu();
                    }
                }
            });
        }
    });
    if !x.tried_ok {
        fog(ui, "After a good try, it can run as a routine or as a workflow step. Paying, sending, deleting and publishing always ask, however often it has run.");
    }
}

/// "Show it again": which steps, and where to start.
fn redo_form(ctx: &egui::Context, app: &mut App) {
    let Some((skill, mut from, mut to, mut start)) = VIEW.with(|v| v.borrow().redo.clone()) else { return };
    let Some(s) = app.learn.skills.iter().find(|s| s.id == skill).cloned() else {
        VIEW.with(|v| v.borrow_mut().redo = None);
        return;
    };
    let steps = s.taught.as_ref().map(|x| x.draft.steps.clone()).unwrap_or_default();
    let mut close = false;
    scrim(ctx, "teach_redo_dim");
    egui::Area::new(egui::Id::new("teach_redo")).sense(BLOCK).order(egui::Order::Foreground).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
        let w = (ctx.screen_rect().width() - 60.0).clamp(320.0, 620.0);
        float_frame().inner_margin(egui::Margin::same(26.0)).show(ui, |ui| {
            ui.set_width(w);
            ui.spacing_mut().item_spacing.y = 10.0;
            heading(ui, &format!("Show part of \u{201c}{}\u{201d} again", s.name));
            for (k, st) in steps.iter().enumerate() {
                fog(ui, &format!("{}. {st}", k + 1));
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ink(ui, "Steps");
                add_named_text(ui, egui::TextEdit::singleline(&mut from).font(text_font(15.0)).desired_width(ts(15.0) * 3.0), "From step");
                ink(ui, "to");
                add_named_text(ui, egui::TextEdit::singleline(&mut to).font(text_font(15.0)).desired_width(ts(15.0) * 3.0), "To step");
            });
            ink(ui, "Start at (optional)");
            add_named_text(ui, egui::TextEdit::singleline(&mut start).font(text_font(15.0)).desired_width(w).hint_text("https://\u{2026}"), "Start at");
            fog(ui, "Only those steps change; the rest of the skill stays. The skill before is kept as a version.");
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                let a = from.trim().parse::<usize>().ok().filter(|n| *n >= 1);
                let b = to.trim().parse::<usize>().ok().filter(|n| *n >= 1);
                if crate::creator::primary_button(ui, "Start recording", a.is_some() && b.is_some()).clicked() {
                    if let (Some(a), Some(b)) = (a, b) {
                        match app.teach_redo(skill, a - 1, b - 1, &start) {
                            Ok(()) => close = true,
                            Err(e) => app.say(e),
                        }
                    }
                }
                if quiet(ui, "Cancel").clicked() {
                    close = true;
                }
            });
        });
    });
    VIEW.with(|v| v.borrow_mut().redo = if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) { None } else { Some((skill, from, to, start)) });
}

/// Whether an agent's finished answer can become a skill: the last answer
/// of a job that did something.
pub fn skill_ok(app: &App, idx: usize, msg: u64) -> bool {
    let a = &app.agents[idx];
    if a.session == crate::model::SessionState::Working {
        return false;
    }
    let Some(at) = a.messages.iter().position(|m| m.id == msg) else { return false };
    let next_is_agent = a.messages.get(at + 1).is_some_and(|m| m.speaker == crate::model::Speaker::Agent);
    let did = a.messages[..at].iter().rev().take_while(|m| !matches!(m.speaker, crate::model::Speaker::Me | crate::model::Speaker::Peer)).any(|m| m.kind == crate::model::MsgKind::ToolCall);
    !next_is_agent && did
}

/// "Turn this into a skill", pressed: the same review, draft and try.
pub fn skill_now(app: &mut App, idx: usize, msg: u64) {
    let agent = app.agents[idx].id;
    match app.teach_from_job(agent, msg) {
        Ok(()) => open_sheet(),
        Err(e) => app.say(e),
    }
}

/// A view for pictures and the layout test.
pub fn demo_view(app: &mut App, which: &str) {
    // a picture starts clean: nothing left open from another view
    VIEW.with(|v| *v.borrow_mut() = View::default());
    let Some(agent) = app.agents.iter().find(|a| a.provider.is_real() && !a.archived).or_else(|| app.agents.first()).map(|a| a.id) else { return };
    let mut t = crate::showme::Teaching::new(agent, "The March sales report, saved as a CSV in Downloads", "https://shop.example/admin");
    let ev: Vec<serde_json::Value> = serde_json::from_str(DEMO_EVENTS).unwrap_or_default();
    t.take(&ev);
    match which {
        "teach-setup" => {
            open_setup(agent);
            return;
        }
        "teach-recording" => {
            t.phase = Phase::Recording;
            t.set_recorded(std::time::Duration::from_secs(9 * 60 + 12));
            t.warned = true;
        }
        "teach-review" => {
            t.phase = Phase::Review;
            open_sheet();
        }
        _ => {
            t.phase = Phase::Draft;
            let d = crate::showme::parse_draft(&serde_json::json!({
                "name": "Monthly sales report",
                "when": "the person asks for a month's sales report",
                "needs": ["Signed in to the shop admin"],
                "steps": ["Open the shop admin's Reports page", "Ask the person to sign in if the page asks", "Choose the month in \u{201c}Month\u{201d}", "Click \u{201c}Make report\u{201d}", "Click \u{201c}Download CSV\u{201d}"],
                "changes": [{"value": "March", "question": "Is \u{2018}March\u{2019} different every month?"}],
                "check": "The CSV is in Downloads and its rows are for that month",
                "missing": "If there are no orders that month, say so; don't make an empty report",
                "ask_first": ["Before emailing the report to anyone"]
            }))
            .ok();
            t.scan = d.as_ref().map(crate::showme::check);
            t.draft = d;
            if which == "teach-tried" || which == "teach-saved" {
                if let Some(d) = t.draft.as_mut() {
                    d.changes[0].changes = Some(true);
                }
                t.try_done = true;
                t.tried = vec![
                    crate::showme::Tried { action: "Go to https://shop.example/admin/reports".into(), step: Some(0), allowed: Some(true) },
                    crate::showme::Tried { action: "Choose [\"February\"] in \u{201c}Month\u{201d}".into(), step: Some(2), allowed: Some(true) },
                    crate::showme::Tried { action: "Click \u{201c}Make report\u{201d}".into(), step: Some(3), allowed: Some(true) },
                ];
            }
            if which == "teach-saved" {
                app.teaching = Some(t);
                let _ = app.teach_save();
                return;
            }
            open_sheet();
        }
    }
    app.teaching = Some(t);
}

/// What the browser reports for the pictures: a real recording's shape.
pub const DEMO_EVENTS: &str = r#"[
 {"k":"go","url":"https://shop.example/admin"},{"k":"title","url":"https://shop.example/admin","title":"Shop admin"},
 {"k":"click","role":"link","name":"Reports","url":"https://shop.example/admin"},
 {"k":"go","url":"https://shop.example/admin/reports?session=8f3a9c27b1e44d0f9a2b77c3e1d5f604"},
 {"k":"signin","role":"text box","name":"Password","field":"pw","url":"https://shop.example/admin/reports"},
 {"k":"choose","role":"list","name":"Month","value":"March","url":"https://shop.example/admin/reports"},
 {"k":"type","role":"text box","name":"Note","value":"for the team","url":"https://shop.example/admin/reports"},
 {"k":"click","role":"button","name":"Make report","url":"https://shop.example/admin/reports"},
 {"k":"submit","name":"","url":"https://shop.example/admin/reports"},
 {"k":"go","url":"https://shop.example/admin/reports/done?m=March&pw=hunter2"},
 {"k":"click","role":"link","name":"Download CSV","url":"https://shop.example/admin/reports/done"},
 {"k":"download","name":"sales-march.csv","url":"https://shop.example/files/sales-march.csv"}
]"#;
