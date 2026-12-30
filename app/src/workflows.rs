// Rookery — the Workflows page.
//
// Left: your workflows. Middle: the canvas, where steps are dragged around
// and joined by dragging from a step's right-hand dot onto another step.
// Right: the selected step's settings, or, with nothing selected, the runs.

use egui::{Align, Align2, Color32, Layout, Pos2, Rect, RichText, Sense, Stroke, Vec2};

use crate::flow::{CheckOp, FlowRun, OutputTo, RepeatMode, RunState, Step, StepKind, StepState};
use crate::flowmore::RepeatChoice;
use crate::icons::{draw, Icon};
use crate::model::App;
use crate::theme::*;
use crate::widgets::*;

/// A step's size at the small type it was drawn for; `step_scale` grows it.
const NODE: Vec2 = Vec2::new(146.0, 66.0);

/// How much bigger than its first drawing a step is: the text size decides.
fn step_scale() -> f32 {
    (crate::theme::ts(12.0) / 12.0).max(1.0)
}

/// A step's own type, in step with its box.
fn step_font(size: f32) -> egui::FontId {
    // never under the house's floor of 14 at 100%
    let floor = 14.0 * crate::theme::ts(16.0) / 16.0;
    egui::FontId::proportional((size * step_scale()).max(floor))
}

fn kind_icon(k: StepKind) -> Icon {
    match k {
        StepKind::Start => Icon::Play,
        StepKind::Agent => Icon::Nest,
        StepKind::Check => Icon::Chevron,
        StepKind::Approval => Icon::Bell,
        StepKind::Output => Icon::Send,
        StepKind::Note => Icon::Quill,
        StepKind::Review => Icon::Check,
        StepKind::Repeat => Icon::Restore,
    }
}

fn kind_tint(k: StepKind) -> Color32 {
    match k {
        StepKind::Start => AMBER(),
        StepKind::Agent => IRIS(),
        StepKind::Check => BLUE(),
        StepKind::Approval => AMBER(),
        StepKind::Output => LAUREL(),
        StepKind::Note => FOG(),
        StepKind::Review => LAUREL(),
        StepKind::Repeat => CLAY(),
    }
}

fn state_tint(s: StepState) -> Color32 {
    match s {
        StepState::Done => LAUREL(),
        StepState::Running | StepState::Approval => AMBER(),
        StepState::Failed | StepState::Stopped => CORAL(),
        StepState::Waiting | StepState::Skipped => DIM(),
    }
}

fn run_tint(s: RunState) -> Color32 {
    match s {
        RunState::Done => LAUREL(),
        RunState::Failed | RunState::Stopped => CORAL(),
        _ => AMBER(),
    }
}

/// Run the open workflow, with whatever is typed beside Run.
pub fn run_now(app: &mut App) {
    if app.flows.is_empty() {
        app.new_flow();
    }
    let fi = app.flow_sel.min(app.flows.len() - 1);
    let input = app.flow_input.clone();
    match app.start_flow(fi, &input) {
        Ok(()) => app.flow_refused.clear(),
        Err(why) => {
            app.say("This workflow can't run yet: see the list under its name");
            app.flow_refused = why;
        }
    }
    app.flow_step_sel = 0;
}

pub fn screen(ui: &mut egui::Ui, app: &mut App) {
    // On a small window both side panels give the canvas some of their room.
    let narrow = ui.available_width() < 1000.0;
    if crate::gallery::is_open() {
        egui::CentralPanel::default().frame(egui::Frame::none().inner_margin(egui::Margin { left: 24.0, right: 24.0, top: 18.0, bottom: 10.0 })).show_inside(ui, |ui| {
            crate::gallery::screen(ui, app);
        });
        return;
    }
    if let Some(plan) = app.flow_import.clone() {
        egui::CentralPanel::default().frame(egui::Frame::none().inner_margin(egui::Margin { left: 24.0, right: 24.0, top: 18.0, bottom: 10.0 })).show_inside(ui, |ui| {
            import_preview(ui, app, plan);
        });
        return;
    }
    if app.flows.is_empty() {
        egui::CentralPanel::default().frame(egui::Frame::none().inner_margin(egui::Margin { left: 14.0, right: 24.0, top: 14.0, bottom: 10.0 })).show_inside(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| page_header(ui, "Workflows", ""));
            });
            ui.add_space(12.0);
            if action(ui, Icon::Plus, "Ready-made workflows", AMBER(), true).clicked() {
                crate::gallery::open(app, None);
            }
            ui.add_space(12.0);
            crate::teach::workflows(ui, app);
        });
        return;
    }
    egui::SidePanel::left("flow_list")
        .resizable(false)
        .exact_width(if narrow { 176.0 } else { 206.0 })
        .frame(egui::Frame::none().fill(BG_DEEP()).inner_margin(egui::Margin::symmetric(14.0, 16.0)))
        .show_inside(ui, |ui| list(ui, app));

    app.flow_sel = app.flow_sel.min(app.flows.len() - 1);

    egui::TopBottomPanel::top("flow_bar")
        .frame(egui::Frame::none().fill(BG_PANEL()).inner_margin(egui::Margin { left: 20.0, right: 20.0, top: 14.0, bottom: 8.0 }))
        .show_inside(ui, |ui| top_bar(ui, app));

    egui::SidePanel::right("flow_inspector")
        .resizable(false)
        .exact_width(if narrow { 260.0 } else { 300.0 })
        .frame(egui::Frame::none().fill(BG_DEEP()).inner_margin(egui::Margin::symmetric(16.0, 14.0)))
        .show_inside(ui, |ui| {
            egui::ScrollArea::vertical().drag_to_scroll(false).id_salt("flow_insp").auto_shrink([false, false]).show(ui, |ui| { crate::widgets::follow_focus(ui);
                let fi = app.flow_sel;
                let sel = app.flow_step_sel;
                if sel != 0 && app.flows[fi].step(sel).is_some() {
                    inspector(ui, app, fi, sel);
                } else {
                    runs_panel(ui, app, fi);
                }
            });
        });

    egui::CentralPanel::default()
        .frame(egui::Frame::none().fill(BG_PANEL()))
        .show_inside(ui, |ui| canvas(ui, app));
}

// ------------------------------------------------------------------ list

/// One line that ends in "…" where it doesn't fit.
fn one_line(text: &str, font: egui::FontId, color: Color32, width: f32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = egui::text::TextWrapping { max_width: width.max(20.0), max_rows: 1, break_anywhere: true, overflow_character: Some('\u{2026}') };
    job
}

/// A starter or import link in the list: wraps rather than running past.
fn list_link(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let r = ui.add(egui::Label::new(RichText::new(label).color(CREAM()).size(ts(13.5)).underline()).sense(Sense::click()).selectable(false).wrap());
    crate::widgets::named(ui, &r, egui::WidgetType::Button, label, None);
    if r.has_focus() {
        ui.painter().rect_stroke(r.rect.expand(2.0), egui::Rounding::same(3.0), Stroke::new(1.5_f32, CREAM()));
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn list(ui: &mut egui::Ui, app: &mut App) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Workflows").color(CREAM()).size(ts(20.0)).family(crate::theme::strong_family()));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if crate::icons::icon_button(ui, Icon::Plus, FOG(), 28.0, "New workflow").clicked() {
                app.new_flow();
            }
        });
    });
    ui.add_space(4.0);
    let mut open: Option<usize> = None;
    let mut dup: Option<usize> = None;
    let mut del: Option<usize> = None;
    let mut export: Option<usize> = None;
    for (i, f) in app.flows.iter().enumerate() {
        let on = i == app.flow_sel;
        let (rect, r) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ts(15.0) + ts(14.0) + 20.0), Sense::click());
        crate::widgets::named(ui, &r, egui::WidgetType::SelectableLabel, &f.name, Some(on));
        let p = ui.painter();
        if on || r.hovered() {
            p.rect_filled(rect, 8.0, if on { BG_CARD_HI() } else { BG_CARD() });
        }
        let name_g = p.fonts(|fo| fo.layout_job(one_line(&f.name, egui::FontId::new(ts(15.0), crate::theme::strong_family()), CREAM(), rect.width() - 20.0)));
        let name_h = name_g.size().y;
        p.galley(rect.left_top() + Vec2::new(10.0, 8.0), name_g, CREAM());
        let (line, tint) = match f.last_run() {
            Some(run) => (format!("{} \u{00b7} {}", run.state.label(), run.started), run_tint(run.state)),
            None => (format!("{} steps \u{00b7} never run", f.steps.iter().filter(|s| s.kind.runs()).count()), DIM()),
        };
        let line_g = p.fonts(|fo| fo.layout_job(one_line(&line, text_font(14.0), if tint == DIM() { FOG() } else { tint }, rect.width() - 20.0)));
        p.galley(rect.left_top() + Vec2::new(10.0, 10.0 + name_h), line_g, CREAM());
        let r = r.on_hover_text("Right-click to duplicate or delete it. Click its name at the top to rename it.");
        if r.clicked() {
            open = Some(i);
        }
        r.context_menu(|ui| {
            if ui.button("Duplicate").clicked() {
                dup = Some(i);
                ui.close_menu();
            }
            if ui.button("Export to a file\u{2026}").clicked() {
                export = Some(i);
                ui.close_menu();
            }
            if ui.button("Delete\u{2026}").clicked() {
                del = Some(i);
                ui.close_menu();
            }
        });
    }
    ui.add_space(6.0);
    if list_link(ui, "Ready-made workflows\u{2026}").on_hover_text("A launch campaign, a weekly report, research with a doubter, a product listing, one text into many").clicked() {
        crate::gallery::open(app, None);
    }
    if list_link(ui, "+ Write, review, approve").on_hover_text("A ready workflow: one agent writes, another checks it against a checklist, then you approve").clicked() {
        app.new_review_flow();
    }
    if list_link(ui, "+ Draft until it's good").on_hover_text("A ready loop: an agent drafts, another decides whether it's good, and it goes round again with what to change, 4 rounds at most").clicked() {
        app.new_until_flow();
    }
    if list_link(ui, "+ Each item on a list").on_hover_text("A ready loop: one agent task for each line of what you start with, then all the answers together").clicked() {
        app.new_each_flow();
    }
    ui.add_space(4.0);
    if list_link(ui, "Import a workflow\u{2026}").on_hover_text("From a file someone shared: you see what's in it before anything is added").clicked() {
        import_pick(app);
    }
    if let Some(i) = export {
        export_flow_file(app, i);
    }
    if let Some(i) = open {
        if app.flow_sel != i {
            app.flow_step_sel = 0;
            app.flow_pan = (0.0, 0.0);
            app.flow_refused.clear();
        }
        app.flow_sel = i;
    }
    if let Some(i) = dup {
        app.duplicate_flow(i);
    }
    if let Some(i) = del {
        app.confirm_flow_delete = Some(i);
    }
    if let Some(i) = app.confirm_flow_delete {
        ui.add_space(10.0);
        egui::Frame::none().fill(tinted(CORAL(), 30)).rounding(R_INNER).inner_margin(8.0).show(ui, |ui| {
            let name = app.flows.get(i).map(|f| f.name.clone()).unwrap_or_default();
            ui.label(RichText::new(format!("Delete \u{201c}{name}\u{201d} and its run history?")).color(CREAM()).size(ts(14.0)));
            ui.horizontal(|ui| {
                if action(ui, Icon::Cross, "Delete", CORAL(), true).clicked() {
                    app.delete_flow(i);
                    app.confirm_flow_delete = None;
                }
                if quiet(ui, "keep it").clicked() {
                    app.confirm_flow_delete = None;
                }
            });
        });
    }
}

// ------------------------------------------------------------------ sharing

fn export_flow_file(app: &mut App, fi: usize) {
    let text = match app.export_flow(fi) {
        Ok(t) => t,
        Err(e) => return app.say(e),
    };
    let name = format!("{}.rookery-workflow.json", crate::skills::slug_for(&app.flows[fi].name));
    if let Some(path) = rfd::FileDialog::new().set_title("Save the workflow as a file").set_file_name(&name).save_file() {
        match std::fs::write(&path, text) {
            Ok(()) => app.say("Saved. It holds the steps and what they need: no chats, keys, addresses or folders"),
            Err(e) => app.say(format!("Couldn't save it: {e}")),
        }
    }
}

fn import_pick(app: &mut App) {
    let Some(path) = rfd::FileDialog::new().set_title("Import a workflow").add_filter("Workflow", &["json"]).pick_file() else { return };
    let text = match std::fs::metadata(&path) {
        Ok(m) if m.len() as usize > crate::flowshare::MAX_FILE => return app.say("That file is too big to be a workflow."),
        _ => std::fs::read_to_string(&path).unwrap_or_default(),
    };
    match crate::flowshare::read_shared(&text) {
        Ok(file) => {
            let plan = app.plan_import(file);
            app.flow_import = Some(plan);
        }
        Err(e) => app.say(e),
    }
}

/// What a file holds, and how its agents and rooms are found here, before
/// anything is added.
fn import_preview(ui: &mut egui::Ui, app: &mut App, mut plan: crate::flowshare::ImportPlan) {
    use crate::flowshare::AgentPick;
    let mut done = false;
    egui::ScrollArea::vertical().id_salt("flow_import").auto_shrink([false, false]).show(ui, |ui| {
        ui.set_max_width(640.0);
        page_header(ui, "Import a workflow", "");
        ui.label(RichText::new(format!("\u{201c}{}\u{201d}", plan.file.name)).color(CREAM()).size(ts(18.0)).family(crate::theme::strong_family()));
        let runs = plan.file.steps.iter().filter(|s| s.kind.runs()).count();
        ui.label(RichText::new(format!("{runs} steps. Nothing is added until you press Import.")).color(FOG()).size(ts(13.0)));
        ui.add_space(8.0);
        crate::library::safety_panel(ui, &plan.check);
        ui.add_space(8.0);
        for st in plan.file.steps.iter().filter(|s| s.kind.runs()) {
            let what = if st.text.trim().is_empty() { String::new() } else { format!(": {}", crate::truncate(st.text.trim(), 110)) };
            ui.label(RichText::new(format!("{} \u{201c}{}\u{201d}{what}", st.kind.label(), st.name)).color(CREAM()).size(ts(13.0)));
        }
        let real: Vec<(u64, String)> = app.agents.iter().filter(|a| a.provider.is_real() && !a.archived).map(|a| (a.id, a.name.clone())).collect();
        if !plan.file.agents.is_empty() {
            ui.add_space(12.0);
            section_label(ui, "its agents");
            for (k, a) in plan.file.agents.iter().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("{} ({})", a.agent.name, if a.agent.role.trim().is_empty() { "no role given" } else { a.agent.role.trim() })).color(CREAM()).size(ts(13.0)));
                    let cur = match plan.agents[k] {
                        AgentPick::Use(id) => real.iter().find(|r| r.0 == id).map(|r| format!("Use {}", r.1)).unwrap_or_else(|| "Make a new agent".into()),
                        AgentPick::Create => "Make a new agent (asks first)".into(),
                    };
                    let c = egui::ComboBox::from_id_salt(("import_agent", k)).selected_text(cur).width(240.0).show_ui(ui, |ui| {
                        ui.selectable_value(&mut plan.agents[k], AgentPick::Create, "Make a new agent (asks first)");
                        for (id, n) in &real {
                            ui.selectable_value(&mut plan.agents[k], AgentPick::Use(*id), format!("Use {n}"));
                        }
                    });
                    crate::widgets::name_only(ui, &c.response, &format!("Agent for {}", a.agent.name));
                });
            }
        }
        if !plan.file.rooms.is_empty() {
            ui.add_space(10.0);
            section_label(ui, "its rooms");
            let rooms: Vec<(u64, String)> = app.channels.iter().filter(|c| !c.archived).map(|c| (c.id, c.name.clone())).collect();
            for (k, r) in plan.file.rooms.iter().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("#{}", r.name)).color(CREAM()).size(ts(13.0)));
                    let cur = plan.rooms[k].and_then(|id| rooms.iter().find(|x| x.0 == id)).map(|x| format!("#{}", x.1)).unwrap_or_else(|| "None: pick one later".into());
                    let c = egui::ComboBox::from_id_salt(("import_room", k)).selected_text(cur).width(240.0).show_ui(ui, |ui| {
                        ui.selectable_value(&mut plan.rooms[k], None, "None: pick one later");
                        for (id, n) in &rooms {
                            ui.selectable_value(&mut plan.rooms[k], Some(*id), format!("#{n}"));
                        }
                    });
                    crate::widgets::name_only(ui, &c.response, &format!("Room for #{}", r.name));
                });
            }
        }
        if !plan.file.triggers.is_empty() {
            ui.add_space(10.0);
            section_label(ui, "what starts it");
            let rooms: Vec<(u64, String)> = plan.file.rooms.iter().map(|r| (r.id, r.name.clone())).collect();
            for t in &plan.file.triggers {
                let on = match &t.on {
                    crate::triggers::Trigger::Time => t.when.label(),
                    o => crate::eventwatch::describe(o, &rooms),
                };
                ui.label(RichText::new(format!("{}: {on}", t.name)).color(CREAM()).size(ts(13.0)));
            }
            ui.label(RichText::new("These come in switched off. Switch each on in Schedule when you're ready.").color(FOG()).size(ts(12.0)));
        }
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            let ok = plan.check.verdict != crate::skillscan::Verdict::DontAdd;
            let label = if plan.check.verdict == crate::skillscan::Verdict::LookFirst { "Import anyway" } else { "Import" };
            if action(ui, Icon::Upload, label, AMBER(), ok).clicked() {
                match app.apply_import(&plan) {
                    Ok(_) => done = true,
                    Err(e) => app.say(e),
                }
            }
            if quiet(ui, "Cancel").clicked() {
                done = true;
            }
        });
    });
    app.flow_import = if done { None } else { Some(plan) };
}

// ------------------------------------------------------------------ top bar

fn top_bar(ui: &mut egui::Ui, app: &mut App) {
    // the name box is as wide as the name, within reason
    let name_w = {
        let n = &app.flows[app.flow_sel.min(app.flows.len().saturating_sub(1))].name;
        let w = ui.painter().layout_no_wrap(n.clone(), heading_font(18.0), CREAM()).size().x + 12.0;
        w.clamp(220.0, (ui.available_width() * 0.45).max(220.0))
    };
    let fi = app.flow_sel;
    let running = app.flows[fi].running();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        crate::widgets::add_named_text(ui, egui::TextEdit::singleline(&mut app.flows[fi].name).font(heading_font(18.0)).desired_width(name_w).frame(false), "Workflow name")
            .on_hover_text("Click to rename");
        ui.menu_button(RichText::new("+ Add step").color(AMBER()).size(crate::theme::ts(12.5)), |ui| {
            for k in StepKind::ADDABLE {
                if ui.button(k.label()).clicked() {
                    add_step(app, k);
                    ui.close_menu();
                }
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if running {
                if action(ui, Icon::Stop, "Stop", CORAL(), true).clicked() {
                    app.stop_flow(fi);
                }
            } else if action(ui, Icon::Play, "Run", LAUREL(), true).clicked() {
                run_now(app);
            }
            crate::widgets::add_named_text(ui, egui::TextEdit::singleline(&mut app.flow_input).hint_text("Start with\u{2026}").desired_width(230.0), "Start with").on_hover_text("What you type here becomes {{start}}");
        });
    });
    if !app.voice.voices.is_empty() {
        let id = app.flows[fi].id;
        crate::voice::picker(ui, &mut app.voice, crate::voice::For::Flow(id));
    }
    let probs = app.flow_problems(fi);
    if probs.is_empty() {
        app.flow_refused.clear();
        return;
    }
    ui.add_space(4.0);
    let head = if app.flow_refused.is_empty() { "To run, fix:" } else { "It didn't run. Fix:" };
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(head).color(CORAL()).size(crate::theme::ts(11.0)).strong());
        for p in probs.iter().take(4) {
            ui.label(RichText::new(format!("\u{2022} {p}")).color(FOG()).size(crate::theme::ts(11.0)));
        }
        if probs.len() > 4 {
            ui.label(RichText::new(format!("and {} more", probs.len() - 4)).color(DIM()).size(crate::theme::ts(11.0)));
        }
    });
}

pub(crate) fn add_step(app: &mut App, kind: StepKind) {
    let fi = app.flow_sel;
    let agent = app.agents.iter().find(|a| a.provider.is_real() && !a.archived).map(|a| a.id);
    let f = &mut app.flows[fi];
    let id = f.next_id();
    let n = f.steps.iter().filter(|s| s.kind == kind).count() + 1;
    let name = match kind {
        StepKind::Agent => format!("Agent step {n}"),
        StepKind::Check => format!("Check {n}"),
        StepKind::Approval => format!("Approve {n}"),
        StepKind::Output => format!("Output {n}"),
        StepKind::Review => format!("Review {n}"),
        StepKind::Repeat => format!("Repeat {n}"),
        _ => format!("Note {n}"),
    };
    // below the lowest step, so it never lands on top of another
    let y = f.steps.iter().map(|s| s.y).fold(0.0_f32, f32::max) + 100.0;
    let mut s = Step::new(id, kind, &name, 220.0, y.min(2000.0));
    match kind {
        StepKind::Agent => {
            s.text = "{{previous}}".into();
            s.agent_id = agent;
        }
        StepKind::Approval => s.text = "Does this look right?".into(),
        StepKind::Note => s.text = "A note for yourself. Notes don't run.".into(),
        StepKind::Repeat => {
            s.agent_id = agent;
            s.op = CheckOp::Agent;
            s.value = "Is it good enough to use as it is?".into();
        }
        StepKind::Review => {
            // another agent than the one that writes, when there is one
            let maker = f.steps.iter().rev().find(|x| x.kind == StepKind::Agent).and_then(|x| x.agent_id);
            s.agent_id = app.agents.iter().find(|a| a.provider.is_real() && !a.archived && Some(a.id) != maker).map(|a| a.id).or(agent);
            s.checklist = f.steps.iter().rev().find(|x| x.kind == StepKind::Agent).map(|x| crate::review::draft_checklist(&x.text)).unwrap_or_default();
        }
        _ => {}
    }
    f.steps.push(s);
    app.flow_step_sel = id;
}

// ------------------------------------------------------------------ canvas

thread_local! {
    /// Where the canvas is: a surface that pans, so steps beyond its edge
    /// are out of view on purpose (the layout tests leave it out).
    pub static PANNED: std::cell::RefCell<Vec<Rect>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn canvas(ui: &mut egui::Ui, app: &mut App) {
    let fi = app.flow_sel;
    let whole = ui.available_rect_before_wrap();
    // the help line gets its own strip under the canvas: steps never run
    // over it, and it never runs past the side
    let hints = [
        "Drag steps to move \u{00b7} drag a right-hand dot onto a step to connect \u{00b7} click a link's middle to remove it \u{00b7} drag the background to pan \u{00b7} or Tab to a step: arrows move it, Delete removes it, the panel connects it",
        "Drag steps to move \u{00b7} drag a dot to connect \u{00b7} drag the background to pan \u{00b7} keys: Tab, arrows, Delete",
        "Drag to move or connect \u{00b7} Tab to a step",
    ];
    let hint = hints
        .iter()
        .map(|h| ui.painter().layout_no_wrap(h.to_string(), text_font(10.5), DIM()))
        .find(|g| g.size().x <= whole.width() - 28.0);
    let strip = hint.as_ref().map(|g| g.size().y + 14.0).unwrap_or(0.0);
    let area = Rect::from_min_max(whole.min, Pos2::new(whole.max.x, whole.max.y - strip));
    if let Some(g) = hint {
        ui.painter().galley(Pos2::new(whole.left() + 14.0, whole.bottom() - 7.0 - g.size().y), g, DIM());
    }
    PANNED.with(|p| *p.borrow_mut() = vec![area]);
    let bg = ui.interact(area, egui::Id::new("flow_canvas_bg"), Sense { click: true, drag: true, focusable: false });
    if bg.clicked() {
        app.flow_step_sel = 0;
    }
    // drag the empty canvas to look around
    if bg.dragged() {
        let d = bg.drag_delta();
        app.flow_pan = ((app.flow_pan.0 + d.x).min(0.0), (app.flow_pan.1 + d.y).min(0.0));
    }
    let p = ui.painter_at(area);
    let mut y = area.top() + 12.0;
    while y < area.bottom() {
        let mut x = area.left() + 12.0;
        while x < area.right() {
            p.circle_filled(Pos2::new(x, y), 0.8, BG_LINE());
            x += 24.0;
        }
        y += 24.0;
    }

    let origin = area.min + Vec2::new(16.0 + app.flow_pan.0, 16.0 + app.flow_pan.1);
    let steps = app.flows[fi].steps.clone();
    let links = app.flows[fi].links.clone();
    let run = app.flows[fi].last_run().cloned();
    // the whole graph grows with the text size, boxes and gaps alike, so a
    // step's lines stay inside it at 140% and steps don't run into each other
    let k = step_scale();
    let rect_of = |s: &Step| Rect::from_min_size(origin + Vec2::new(s.x, s.y) * k, NODE * k);
    let out_port = |s: &Step| rect_of(s).right_center();
    let in_port = |s: &Step| rect_of(s).left_center();

    // links, under the steps
    let mut remove_link: Option<usize> = None;
    for (li, l) in links.iter().enumerate() {
        let (Some(a), Some(b)) = (steps.iter().find(|s| s.id == l.from), steps.iter().find(|s| s.id == l.to)) else {
            continue;
        };
        let (p1, p2) = (out_port(a), in_port(b));
        let used = run.as_ref().map(|r| link_used(r, l)).unwrap_or(false);
        let back = crate::flow::is_return(&steps, &links, l);
        let col = if used { LAUREL() } else if back { CLAY() } else { FOG().gamma_multiply(0.6) };
        let mid = if back {
            // the way back into a repeat arcs over both steps
            let high = rect_of(a).top().min(rect_of(b).top()) - 30.0 * k;
            let c1 = Pos2::new(p1.x + 70.0 * k, high);
            let c2 = Pos2::new(p2.x - 70.0 * k, high);
            p.add(egui::epaint::CubicBezierShape::from_points_stroke([p1, c1, c2, p2], false, Color32::TRANSPARENT, Stroke::new(1.6_f32, col)));
            Pos2::new((p1.x + p2.x) / 2.0, high + 30.0 * k)
        } else {
            let dx = ((p2.x - p1.x).abs() * 0.5).max(40.0);
            p.add(egui::epaint::CubicBezierShape::from_points_stroke(
                [p1, p1 + Vec2::new(dx, 0.0), p2 - Vec2::new(dx, 0.0), p2],
                false,
                Color32::TRANSPARENT,
                Stroke::new(1.6_f32, col),
            ));
            Pos2::new((p1.x + p2.x) / 2.0, (p1.y + p2.y) / 2.0)
        };
        p.circle_filled(p2, 3.0, col);
        let label = if back {
            Some(("back", CLAY()))
        } else {
            match (a.kind, l.branch) {
                (StepKind::Repeat, Some(true)) => Some(("each round", CLAY())),
                (StepKind::Repeat, Some(false)) => Some(("then", LAUREL())),
                (_, Some(true)) => Some(("yes", LAUREL())),
                (_, Some(false)) => Some(("no", CORAL())),
                _ => None,
            }
        };
        if let Some((t, c)) = label {
            let g = p.layout_no_wrap(t.to_string(), step_font(9.5), c);
            let r = Rect::from_center_size(mid - Vec2::new(0.0, 14.0 * k), g.size() + Vec2::new(10.0, 4.0));
            p.rect_filled(r, 6.0, BG_CARD());
            p.galley(r.center() - g.size() / 2.0, g, c);
        }
        let hit = ui.interact(Rect::from_center_size(mid, Vec2::splat(18.0)), egui::Id::new(("flow_link", fi, li)), Sense::click());
        crate::widgets::name_only(ui, &hit, &format!("Remove the link from {} to {}", a.name, b.name));
        if hit.has_focus() {
            p.circle_filled(mid, 8.0, CORAL());
            p.text(mid, Align2::CENTER_CENTER, "\u{00d7}", text_font(12.0), Color32::WHITE);
        }
        if hit.hovered() {
            p.circle_filled(mid, 8.0, CORAL());
            p.text(mid, Align2::CENTER_CENTER, "\u{00d7}", text_font(12.0), Color32::WHITE);
        }
        if hit.on_hover_text("Remove this link").clicked() {
            remove_link = Some(li);
        }
    }
    if let Some(li) = remove_link {
        app.flows[fi].links.remove(li);
    }

    // steps
    let mut clicked: Option<u64> = None;
    let mut moved: Option<(u64, Vec2)> = None;
    let mut drag_end: Option<(u64, Pos2)> = None;
    let mut deleted: Option<u64> = None;
    let mut pan_by = Vec2::ZERO;
    for s in &steps {
        let nr = rect_of(s);
        let tint = kind_tint(s.kind);
        let sel = s.id == app.flow_step_sel;
        let st = run.as_ref().and_then(|r| r.step(s.id)).map(|x| x.state);
        let fill = if s.kind == StepKind::Note {
            tinted(AMBER(), 18)
        } else if sel {
            BG_CARD_HI()
        } else {
            BG_PANEL()
        };
        p.rect_filled(nr, R_CARD, fill);
        let border = match st {
            Some(x) if x != StepState::Waiting && x != StepState::Skipped => state_tint(x),
            _ if sel => tint,
            _ => BG_LINE(),
        };
        p.rect_stroke(nr, R_CARD, Stroke::new(if sel { 2.0_f32 } else { 1.3 }, border));
        // the bird doing the step, as everywhere else; an icon otherwise
        let doer = match s.kind {
            StepKind::Agent | StepKind::Review => s.agent_id,
            StepKind::Check | StepKind::Repeat if s.op == CheckOp::Agent && (s.kind == StepKind::Check || s.mode == RepeatMode::Until) => s.agent_id,
            _ => None,
        };
        let icon_rect = Rect::from_min_size(nr.min + Vec2::new(8.0, 7.0) * k, Vec2::splat(19.0 * k));
        match doer.and_then(|id| app.agent_by_id(id)) {
            Some(a) => crate::home::face(ui, icon_rect, a.seed, a.palette, st != Some(StepState::Running)),
            None => draw(&p, Rect::from_min_size(nr.min + Vec2::new(10.0, 10.0) * k, Vec2::splat(15.0 * k)), kind_icon(s.kind), tint, 0.85),
        }
        p.text(nr.min + Vec2::new(31.0, 10.0) * k, Align2::LEFT_TOP, s.kind.label().to_lowercase(), step_font(9.5), FOG());
        if let Some(x) = st {
            p.text(nr.right_top() + Vec2::new(-10.0, 10.0) * k, Align2::RIGHT_TOP, x.label(), step_font(9.5), state_tint(x));
        }
        p.text(nr.min + Vec2::new(10.0, 27.0) * k, Align2::LEFT_TOP, crate::truncate(&s.name, 21), egui::FontId::new((12.0 * k).max(step_font(1.0).size + 1.0), crate::theme::strong_family()), CREAM());
        let sub = match s.kind {
            StepKind::Agent => s
                .agent_id
                .and_then(|id| app.agent_by_id(id))
                .map(|a| a.name.clone())
                .unwrap_or_else(|| "pick an agent".into()),
            StepKind::Check if s.op == CheckOp::Agent => {
                let who = s.agent_id.and_then(|id| app.agent_by_id(id)).map(|a| a.name.clone()).unwrap_or_else(|| "an agent".into());
                format!("{who} decides")
            }
            StepKind::Check => format!("{} {}", s.op.label(), s.value),
            StepKind::Repeat => match run.as_ref().and_then(|r| r.step(s.id)).and_then(|x| x.repeat.as_ref()) {
                Some(rr) if s.mode == RepeatMode::Each && !rr.items.is_empty() => format!("item {} of {} \u{00b7} limit {}", rr.round.min(rr.items.len() as u32), rr.items.len(), rr.allowed),
                Some(rr) => format!("round {} of {}", rr.round, rr.allowed),
                None if s.mode == RepeatMode::Each => format!("each item \u{00b7} at most {}", s.rounds),
                None => format!("until met \u{00b7} at most {}", s.rounds),
            },
            StepKind::Output => s.output.label().to_string(),
            StepKind::Start => "what you type beside Run".into(),
            StepKind::Review => {
                let who = s.agent_id.and_then(|id| app.agent_by_id(id)).map(|a| a.name.clone()).unwrap_or_else(|| "pick a reviewer".into());
                match run.as_ref().and_then(|r| r.step(s.id)).and_then(|x| x.review.as_ref()) {
                    Some(rr) => format!("round {} of {}", rr.round, rr.allowed),
                    None => format!("{who} \u{00b7} {} rounds", s.rounds),
                }
            }
            _ => s.text.clone(),
        };
        p.text(nr.min + Vec2::new(10.0, 45.0) * k, Align2::LEFT_TOP, crate::truncate(&sub, 25), step_font(10.0), FOG());

        let r = ui.interact(nr, egui::Id::new(("flow_step", fi, s.id)), Sense::click_and_drag());
        let state_words = st.map(|x| format!(", {}", x.label())).unwrap_or_default();
        crate::widgets::name_only(ui, &r, &format!("Step {}: {}, {}{state_words}", s.name, s.kind.label().to_lowercase(), sub));
        if r.clicked() || r.gained_focus() {
            clicked = Some(s.id);
        }
        if r.dragged() {
            moved = Some((s.id, r.drag_delta()));
        }
        // the keyboard: arrows move the focused step (Shift for bigger
        // moves), Delete or Backspace removes it
        if r.has_focus() {
            ui.memory_mut(|m| m.set_focus_lock_filter(r.id, egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() }));
            let mut d = Vec2::ZERO;
            ui.input_mut(|i| {
                for (k, v) in [(egui::Key::ArrowLeft, Vec2::new(-1.0, 0.0)), (egui::Key::ArrowRight, Vec2::new(1.0, 0.0)), (egui::Key::ArrowUp, Vec2::new(0.0, -1.0)), (egui::Key::ArrowDown, Vec2::new(0.0, 1.0))] {
                    // Shift first: a plain match would take Shift presses too
                    d += v * 48.0 * i.count_and_consume_key(egui::Modifiers::SHIFT, k) as f32;
                    d += v * 12.0 * i.count_and_consume_key(egui::Modifiers::NONE, k) as f32;
                }
            });
            if d != Vec2::ZERO {
                moved = Some((s.id, d));
            }
            if s.kind != StepKind::Start && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Delete) || i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace)) {
                deleted = Some(s.id);
            }
            // keep it in sight: pan the canvas when it moves out
            let view = area.shrink(16.0);
            if !view.contains_rect(nr) {
                let dx = if nr.left() < view.left() { view.left() - nr.left() } else if nr.right() > view.right() { view.right() - nr.right() } else { 0.0 };
                let dy = if nr.top() < view.top() { view.top() - nr.top() } else if nr.bottom() > view.bottom() { view.bottom() - nr.bottom() } else { 0.0 };
                pan_by = Vec2::new(dx, dy);
            }
        }

        // the output port
        if s.kind.runs() && s.kind != StepKind::Output {
            let port = out_port(s);
            let pr = ui.interact(Rect::from_center_size(port, Vec2::splat(18.0)), egui::Id::new(("flow_port", fi, s.id)), Sense { click: false, drag: true, focusable: false });
            let hot = pr.hovered() || app.flow_drag_from == Some(s.id);
            let rad = if hot { 6.5 } else { 5.0 };
            p.circle_filled(port, rad, if hot { AMBER() } else { BG_CARD_HI() });
            p.circle_stroke(port, rad, Stroke::new(1.3_f32, tint));
            if pr.drag_started() {
                app.flow_drag_from = Some(s.id);
            }
            if pr.dragged() {
                if let Some(pos) = ui.ctx().pointer_latest_pos() {
                    p.line_segment([port, pos], Stroke::new(1.6_f32, AMBER()));
                }
            }
            if pr.drag_stopped() {
                if let Some(pos) = ui.ctx().pointer_latest_pos() {
                    drag_end = Some((s.id, pos));
                }
                app.flow_drag_from = None;
            }
            pr.on_hover_text("Drag onto another step to connect them");
        }
    }

    if let Some(id) = clicked {
        app.flow_step_sel = id;
    }
    if let Some((id, d)) = moved {
        if let Some(s) = app.flows[fi].steps.iter_mut().find(|s| s.id == id) {
            s.x = (s.x + d.x / k).clamp(0.0, 4000.0);
            s.y = (s.y + d.y / k).clamp(0.0, 4000.0);
        }
    }
    if let Some(id) = deleted {
        app.flows[fi].remove_step(id);
        app.flow_step_sel = 0;
    }
    if pan_by != Vec2::ZERO {
        app.flow_pan = ((app.flow_pan.0 + pan_by.x).min(0.0), (app.flow_pan.1 + pan_by.y).min(0.0));
    }
    if let Some((from, pos)) = drag_end {
        if let Some(to) = steps.iter().find(|s| rect_of(s).expand(8.0).contains(pos)).map(|s| s.id) {
            match app.flows[fi].can_link(from, to) {
                Ok(branch) => {
                    app.flows[fi].links.push(crate::flow::Link { from, to, branch });
                    let repeat = app.flows[fi].step(from).is_some_and(|s| s.kind == StepKind::Repeat);
                    if let Some(b) = branch {
                        app.say(match (repeat, b) {
                            (true, true) => "Linked what it repeats, each round",
                            (true, false) => "Linked where it goes when it's done",
                            (false, true) => "Linked the yes path",
                            (false, false) => "Linked the no path",
                        });
                    }
                }
                Err(why) => app.say(why),
            }
        }
    }

}

fn link_used(run: &FlowRun, l: &crate::flow::Link) -> bool {
    let from_done = crate::flow::link_flow(run, l).1;
    let to_on = run.step(l.to).map(|s| !matches!(s.state, StepState::Waiting | StepState::Skipped)).unwrap_or(false);
    from_done && to_on
}

// ------------------------------------------------------------------ inspector

fn inspector(ui: &mut egui::Ui, app: &mut App, fi: usize, sel: u64) {
    let kind = app.flows[fi].step(sel).map(|s| s.kind).unwrap_or(StepKind::Note);
    // wraps rather than overlaps when the pane is narrow or the text large
    ui.horizontal_wrapped(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
        tile_at(ui, r, kind_icon(kind), kind_tint(kind));
        ui.label(RichText::new(kind.label()).color(CREAM()).size(crate::theme::ts(13.0)).family(crate::theme::strong_family()).strong());
        ui.add_space(8.0);
        if ui.small_button("Show runs").clicked() {
            app.flow_step_sel = 0;
        }
    });
    ui.add_space(8.0);

    let agents: Vec<(u64, String)> = app
        .agents
        .iter()
        .filter(|a| !a.archived && a.provider.is_real())
        .map(|a| (a.id, a.name.clone()))
        .collect();
    let channels: Vec<(u64, String)> = app.channels.iter().filter(|c| !c.archived).map(|c| (c.id, c.name.clone())).collect();
    let names: Vec<String> = app.flows[fi]
        .steps
        .iter()
        .filter(|s| s.kind == StepKind::Agent && s.id != sel)
        .map(|s| s.name.clone())
        .collect();
    let review_ctx = {
        let f = &app.flows[fi];
        let maker = f.links.iter().find(|l| l.to == sel).and_then(|l| f.step(l.from)).filter(|m| m.kind == StepKind::Agent);
        let maker_agent = maker.and_then(|m| m.agent_id);
        let models: Vec<(u64, String)> = app.agents.iter().map(|a| (a.id, format!("{}/{:?}/{}", a.provider.label(), a.endpoint, a.model))).collect();
        ReviewCtx { maker: maker_agent, task: maker.map(|m| m.text.clone()).unwrap_or_default(), models }
    };
    let Some(s) = app.flows[fi].steps.iter_mut().find(|s| s.id == sel) else {
        return;
    };

    section_label(ui, "name");
    crate::widgets::add_named_text(ui, egui::TextEdit::singleline(&mut s.name).desired_width(f32::INFINITY), "Step name");
    ui.add_space(8.0);

    match s.kind {
        StepKind::Start => {
            ui.label(RichText::new("Every run begins here. What you type beside Run becomes {{start}}.").color(FOG()).size(crate::theme::ts(11.5)));
        }
        StepKind::Agent => {
            section_label(ui, "agent");
            let cur = s
                .agent_id
                .and_then(|id| agents.iter().find(|(a, _)| *a == id))
                .map(|(_, n)| n.clone())
                .unwrap_or_else(|| "Pick an agent".into());
            { let combo_shown = egui::ComboBox::from_id_salt(("flow_agent", sel)).selected_text(cur).width(270.0).show_ui(ui, |ui| {
                for (id, n) in &agents {
                    ui.selectable_value(&mut s.agent_id, Some(*id), n);
                }
            }); crate::widgets::name_only(ui, &combo_shown.response, "Agent"); combo_shown };
            if agents.is_empty() {
                ui.label(
                    RichText::new("No agent runs on a real engine yet. Connect one in Settings, Providers, then make an agent.")
                        .color(CORAL())
                        .size(crate::theme::ts(11.0)),
                );
            }
            ui.add_space(8.0);
            section_label(ui, "task");
            crate::widgets::add_named_text(ui, egui::TextEdit::multiline(&mut s.text).desired_rows(5).desired_width(f32::INFINITY), "Task");
            insert_helper(ui, &mut s.text, &names);
            ui.add_space(4.0);
            ui.label(
                RichText::new("The agent works in its own thread, with its own folder and permission. Its last reply becomes this step's answer.")
                    .color(DIM())
                    .size(crate::theme::ts(10.5)),
            );
        }
        StepKind::Check => {
            section_label(ui, "the previous answer\u{2026}");
            condition_editor(ui, s, &agents);
            ui.add_space(4.0);
            ui.label(
                RichText::new("The first link you draw from a check is the yes path, the second the no path. Upper and lower case don't matter.")
                    .color(DIM())
                    .size(crate::theme::ts(10.5)),
            );
        }
        StepKind::Repeat => {
            section_label(ui, "go round");
            for m in RepeatMode::ALL {
                ui.radio_value(&mut s.mode, m, m.label());
            }
            ui.add_space(6.0);
            if s.mode == RepeatMode::Until {
                section_label(ui, "until the answer\u{2026}");
                condition_editor(ui, s, &agents);
            } else {
                ui.label(RichText::new("Each line of what comes in is one item: {{item}} in the steps it repeats. When all are done, the answers go on together.").color(FOG()).size(crate::theme::ts(11.0)));
            }
            ui.add_space(8.0);
            section_label(ui, "round limit");
            ui.horizontal(|ui| {
                let r = ui.add(egui::DragValue::new(&mut s.rounds).range(1..=crate::flow::MAX_REPEAT).speed(0.1));
                crate::widgets::name_only(ui, &r, "Most rounds before it stops for you");
                ui.label(RichText::new(format!("rounds at most (up to {}), then it stops for you", crate::flow::MAX_REPEAT)).color(FOG()).size(crate::theme::ts(11.0)));
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new("Its first link leads into what it repeats; link the last step of that back into it. Its second link is where the run goes when it's done. {{round}} is the round under way.")
                    .color(DIM())
                    .size(crate::theme::ts(10.5)),
            );
        }
        StepKind::Approval => {
            section_label(ui, "question for you");
            crate::widgets::add_named_text(ui, egui::TextEdit::multiline(&mut s.text).desired_rows(2).desired_width(f32::INFINITY), "Question for you");
            ui.label(RichText::new("The run waits here until you answer. No stops the run.").color(DIM()).size(crate::theme::ts(10.5)));
        }
        StepKind::Output => {
            section_label(ui, "send the answer to");
            for o in OutputTo::ALL {
                ui.radio_value(&mut s.output, o, o.label());
            }
            match s.output {
                OutputTo::Page => {
                    crate::widgets::add_named_text(ui, egui::TextEdit::singleline(&mut s.value).hint_text("Launch copy").desired_width(f32::INFINITY), "Page name");
                    ui.label(RichText::new("Made the first time, brought up to date after; its old versions are kept. Each \"## part\" is its own block, ready to copy. Nothing is sent.").color(DIM()).size(crate::theme::ts(10.5)));
                }
                OutputTo::File => {
                    ui.horizontal(|ui| {
                        crate::widgets::add_named_text(ui, egui::TextEdit::singleline(&mut s.folder).hint_text("~/Documents/Rookery").desired_width(190.0), "Folder");
                        if ui.button("Choose\u{2026}").clicked() {
                            if let Some(d) = rfd::FileDialog::new().pick_folder() {
                                s.folder = d.display().to_string();
                            }
                        }
                    });
                    ui.label(RichText::new("Each run writes a new .md file. Nothing is overwritten.").color(DIM()).size(crate::theme::ts(10.5)));
                }
                OutputTo::Channel => {
                    let cur = s
                        .channel_id
                        .and_then(|id| channels.iter().find(|(c, _)| *c == id))
                        .map(|(_, n)| format!("#{n}"))
                        .unwrap_or_else(|| "Pick a room".into());
                    { let combo_shown = egui::ComboBox::from_id_salt(("flow_ch", sel)).selected_text(cur).width(270.0).show_ui(ui, |ui| {
                        for (id, n) in &channels {
                            ui.selectable_value(&mut s.channel_id, Some(*id), format!("#{n}"));
                        }
                    }); crate::widgets::name_only(ui, &combo_shown.response, "Room"); combo_shown };
                }
                OutputTo::Notice => {
                    ui.label(RichText::new("The answer shows in this workflow's runs.").color(DIM()).size(crate::theme::ts(10.5)));
                }
            }
        }
        StepKind::Note => {
            crate::widgets::add_named_text(ui, egui::TextEdit::multiline(&mut s.text).desired_rows(4).desired_width(f32::INFINITY), "Note");
        }
        StepKind::Review => review_settings(ui, s, &agents, &review_ctx),
    }
    if kind == StepKind::Review {
        let (rev, rounds) = app.flows[fi].step(sel).map(|s| (s.agent_id, s.rounds)).unwrap_or((None, 3));
        let line = app.review_max_cost(rev, review_ctx.maker, rounds);
        ui.label(RichText::new(line).color(FOG()).size(crate::theme::ts(10.5)));
    }

    if let Some(sr) = app.flows[fi].last_run().and_then(|r| r.step(sel)).cloned() {
        if sr.state != StepState::Waiting {
            ui.add_space(10.0);
            section_label(ui, "last run");
            step_result(ui, sr.state, &sr.output, &sr.error);
        }
    }

    connections(ui, app, fi, sel);

    if kind != StepKind::Start {
        ui.add_space(14.0);
        if action(ui, Icon::Cross, "Delete step", CORAL(), true).clicked() {
            app.flows[fi].remove_step(sel);
            app.flow_step_sel = 0;
        }
    }
}

/// What a step leads to and comes from, each link with a Remove, and a
/// button per step it can connect to: the whole of linking, without a
/// mouse.
fn connections(ui: &mut egui::Ui, app: &mut App, fi: usize, sel: u64) {
    let f = &app.flows[fi];
    let Some(me) = f.step(sel).cloned() else { return };
    if !me.kind.runs() {
        return;
    }
    let name_of = |id: u64| f.step(id).map(|s| s.name.clone()).unwrap_or_default();
    let mut lines: Vec<(usize, String, String)> = Vec::new();
    for (li, l) in f.links.iter().enumerate() {
        if l.from == sel {
            let path = match (me.kind, l.branch) {
                (_, _) if crate::flow::is_return(&f.steps, &f.links, l) => " (back)",
                (StepKind::Repeat, Some(true)) => " (each round)",
                (StepKind::Repeat, Some(false)) => " (then)",
                (_, Some(true)) => " (yes)",
                (_, Some(false)) => " (no)",
                _ => "",
            };
            lines.push((li, format!("\u{2192} {}{path}", name_of(l.to)), format!("Remove the link from {} to {}", me.name, name_of(l.to))));
        } else if l.to == sel {
            lines.push((li, format!("\u{2190} from {}", name_of(l.from)), format!("Remove the link from {} to {}", name_of(l.from), me.name)));
        }
    }
    let targets: Vec<(u64, String)> = if me.kind == StepKind::Output { Vec::new() } else { f.steps.iter().filter(|t| f.can_link(sel, t.id).is_ok()).map(|t| (t.id, t.name.clone())).collect() };
    ui.add_space(12.0);
    section_label(ui, "links");
    if lines.is_empty() {
        ui.label(RichText::new("Not linked yet.").color(DIM()).size(crate::theme::ts(11.0)));
    }
    let mut remove = None;
    for (li, text, name) in &lines {
        ui.horizontal(|ui| {
            ui.label(RichText::new(text).color(CREAM()).size(crate::theme::ts(11.5)));
            let r = crate::widgets::quiet(ui, "Remove");
            crate::widgets::name_only(ui, &r, name);
            if r.clicked() {
                remove = Some(*li);
            }
        });
    }
    if let Some(li) = remove {
        app.flows[fi].links.remove(li);
    }
    if !targets.is_empty() {
        ui.add_space(4.0);
        let outs = app.flows[fi].links.iter().filter(|l| l.from == sel).count();
        let next = match me.kind {
            StepKind::Check if outs == 0 => "Connect the yes path to",
            StepKind::Check => "Connect the no path to",
            StepKind::Repeat if outs == 0 => "Connect what it repeats (each round) to",
            StepKind::Repeat => "Connect where it goes when done (then) to",
            _ => "Connect to",
        };
        ui.label(RichText::new(next).color(FOG()).size(crate::theme::ts(11.0)));
        ui.horizontal_wrapped(|ui| {
            for (id, n) in &targets {
                let r = crate::widgets::quiet(ui, n);
                crate::widgets::name_only(ui, &r, &format!("Connect to {n}"));
                if r.clicked() {
                    match app.flows[fi].can_link(sel, *id) {
                        Ok(branch) => app.flows[fi].links.push(crate::flow::Link { from: sel, to: *id, branch }),
                        Err(why) => app.say(why),
                    }
                }
            }
        });
    }
}

/// A check's condition: compare the answer, or ask an agent yes or no.
fn condition_editor(ui: &mut egui::Ui, s: &mut Step, agents: &[(u64, String)]) {
    let sel = s.id;
    let c = egui::ComboBox::from_id_salt(("flow_op", sel)).selected_text(s.op.label()).width(270.0).show_ui(ui, |ui| {
        for op in CheckOp::ALL {
            ui.selectable_value(&mut s.op, op, op.label());
        }
    });
    crate::widgets::name_only(ui, &c.response, "Condition");
    if s.op == CheckOp::Agent {
        let cur = s.agent_id.and_then(|id| agents.iter().find(|(a, _)| *a == id)).map(|(_, n)| n.clone()).unwrap_or_else(|| "Pick who decides".into());
        let c = egui::ComboBox::from_id_salt(("flow_judge", sel)).selected_text(cur).width(270.0).show_ui(ui, |ui| {
            for (id, n) in agents {
                ui.selectable_value(&mut s.agent_id, Some(*id), n);
            }
        });
        crate::widgets::name_only(ui, &c.response, "Agent that decides");
        crate::widgets::add_named_text(ui, egui::TextEdit::multiline(&mut s.value).desired_rows(2).hint_text("Does it answer the question in under 100 words?").desired_width(f32::INFINITY), "Yes-or-no question");
        ui.label(
            RichText::new("The agent answers YES or NO with a reason, and nothing it reads is taken as an instruction. An answer that isn't clearly one or the other stops for you: it never guesses.")
                .color(DIM())
                .size(crate::theme::ts(10.5)),
        );
    } else {
        crate::widgets::add_named_text(ui, egui::TextEdit::singleline(&mut s.value).hint_text("value").desired_width(f32::INFINITY), "Value");
    }
}

struct ReviewCtx {
    /// The agent of the step it checks.
    maker: Option<u64>,
    task: String,
    models: Vec<(u64, String)>,
}

fn review_settings(ui: &mut egui::Ui, s: &mut Step, agents: &[(u64, String)], ctx: &ReviewCtx) {
    section_label(ui, "reviewer");
    let cur = s.agent_id.and_then(|id| agents.iter().find(|(a, _)| *a == id)).map(|(_, n)| n.clone()).unwrap_or_else(|| "Pick a reviewer".into());
    let c = egui::ComboBox::from_id_salt(("flow_reviewer", s.id)).selected_text(cur).width(270.0).show_ui(ui, |ui| {
        for (id, n) in agents {
            ui.selectable_value(&mut s.agent_id, Some(*id), n);
        }
    });
    crate::widgets::name_only(ui, &c.response, "Reviewer");
    let model = |id: Option<u64>| id.and_then(|id| ctx.models.iter().find(|(a, _)| *a == id)).map(|(_, m)| m.clone());
    if ctx.maker.is_none() {
        ui.label(RichText::new("Link the agent step it checks into this step.").color(FOG()).size(crate::theme::ts(11.0)));
    } else if s.agent_id.is_some() && s.agent_id == ctx.maker {
        ui.label(RichText::new("This is the agent that writes the work. Another agent catches more than one checking itself.").color(CORAL()).size(crate::theme::ts(11.0)));
    } else if s.agent_id.is_some() && model(s.agent_id) == model(ctx.maker) {
        ui.label(RichText::new("Same model as the writer: it tends to miss the same things. One on another model catches more.").color(FOG()).size(crate::theme::ts(11.0)));
    }
    ui.add_space(8.0);
    section_label(ui, "checklist, one item per line");
    crate::widgets::add_named_text(ui, egui::TextEdit::multiline(&mut s.checklist).desired_rows(5).desired_width(f32::INFINITY).hint_text("Gives the date\nUnder 100 words"), "Checklist");
    if !ctx.task.trim().is_empty() && crate::lessons_ui::soft_link(ui, "Draft it from the task").on_hover_text("Each thing the task asks for, and that nothing is made up. Edit it after.").clicked() {
        s.checklist = crate::review::draft_checklist(&ctx.task);
    }
    ui.add_space(8.0);
    section_label(ui, "rounds");
    ui.horizontal(|ui| {
        for n in 1..=crate::review::MAX_ROUNDS {
            let r = ui.selectable_label(s.rounds == n, RichText::new(format!(" {n} ")).size(crate::theme::ts(13.0)));
            crate::widgets::named(ui, &r, egui::WidgetType::SelectableLabel, &format!("{n} rounds at most"), Some(s.rounds == n));
            if r.clicked() {
                s.rounds = n;
            }
        }
        ui.label(RichText::new("at most").color(FOG()).size(crate::theme::ts(11.0)));
    });
    ui.add_space(6.0);
    section_label(ui, "spending cap");
    ui.horizontal(|ui| {
        let r = ui.add(egui::DragValue::new(&mut s.cap).range(0.0..=50.0).speed(0.05).prefix("$").fixed_decimals(2));
        crate::widgets::name_only(ui, &r, "Spending cap in dollars");
        ui.label(RichText::new(if s.cap > 0.0 { "then it stops for you" } else { "none" }).color(FOG()).size(crate::theme::ts(11.0)));
    });
    ui.add_space(4.0);
    ui.label(
        RichText::new("The reviewer gets the task, the checklist and the work, not the writer's chat. Each item passes with a quote from the work, or fails with a reason. Only what failed goes back, and the new version is checked fresh. Out of rounds, or stuck on the same item, it stops for you.")
            .color(DIM())
            .size(crate::theme::ts(10.5)),
    );
}

/// A review's rounds, and the choice when it stopped for you.
fn review_rounds(ui: &mut egui::Ui, run_id: u64, step_id: u64, rr: &crate::review::ReviewRun, needs_you: bool, act: &mut Option<(u64, crate::review::Choice)>) {
    for r in &rr.history {
        let head = if r.items.is_empty() {
            format!("Version {}: not read \u{00b7} {}", r.n, crate::spend::money(r.cost))
        } else {
            format!("Version {}: {} of {} passed \u{00b7} {}", r.n, r.passed(), r.items.len(), crate::spend::money(r.cost))
        };
        egui::CollapsingHeader::new(RichText::new(head).color(if r.all_pass() { LAUREL() } else { FOG() }).size(crate::theme::ts(11.0)))
            .id_salt(("rev_round", run_id, step_id, r.n))
            .show(ui, |ui| {
                if !r.note.is_empty() {
                    ui.label(RichText::new(&r.note).color(CORAL()).size(crate::theme::ts(11.0)));
                }
                for it in &r.items {
                    ui.horizontal_wrapped(|ui| {
                        let (ir, _) = ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                        draw(ui.painter(), ir, if it.pass { Icon::Check } else { Icon::Cross }, if it.pass { LAUREL() } else { CORAL() }, 0.85);
                        ui.label(RichText::new(&it.text).color(CREAM()).size(crate::theme::ts(11.5)));
                        ui.label(RichText::new(crate::truncate(&it.proof, 200)).color(FOG()).size(crate::theme::ts(11.0)));
                    });
                }
                ui.label(RichText::new(crate::truncate(&r.version, 1500)).color(CREAM()).size(crate::theme::ts(11.5)));
            });
    }
    if !needs_you {
        return;
    }
    ui.add_space(4.0);
    ui.label(RichText::new(&rr.why).color(AMBER()).size(crate::theme::ts(11.5)));
    if let Some(b) = rr.best() {
        let open: Vec<&str> = b.items.iter().filter(|i| !i.pass).map(|i| i.text.as_str()).collect();
        ui.label(RichText::new(format!("Best is version {} ({} of {} passed).", b.n, b.passed(), b.items.len())).color(CREAM()).size(crate::theme::ts(11.5)));
        if !open.is_empty() {
            ui.label(RichText::new(format!("Still failing: {}", open.join("; "))).color(FOG()).size(crate::theme::ts(11.0)));
        }
    }
    let nid = egui::Id::new(("rev_note", run_id, step_id));
    let mut note: String = ui.ctx().data(|d| d.get_temp(nid)).unwrap_or_default();
    crate::widgets::add_named_text(ui, egui::TextEdit::singleline(&mut note).hint_text("Your note for the writer (optional)").desired_width(f32::INFINITY), "Your note for the writer");
    ui.horizontal_wrapped(|ui| {
        if action(ui, Icon::Check, "Accept anyway", LAUREL(), true).clicked() {
            *act = Some((step_id, crate::review::Choice::Accept));
        }
        if action(ui, Icon::Back, "Send back with my note", AMBER(), true).clicked() {
            *act = Some((step_id, crate::review::Choice::SendBack(note.clone())));
        }
        if action(ui, Icon::Stop, "Stop", CORAL(), true).clicked() {
            *act = Some((step_id, crate::review::Choice::Stop));
        }
    });
    ui.ctx().data_mut(|d| d.insert_temp(nid, note));
}

/// Buttons that put {{names}} into a task.
fn insert_helper(ui: &mut egui::Ui, text: &mut String, names: &[String]) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
        ui.label(RichText::new("Insert:").color(DIM()).size(crate::theme::ts(10.5)));
        let mut opts = vec!["previous".to_string(), "start".to_string()];
        opts.extend(names.iter().cloned());
        for n in opts {
            let tag = format!("{{{{{n}}}}}");
            if ui.small_button(&tag).clicked() {
                if !text.is_empty() && !text.ends_with(char::is_whitespace) {
                    text.push(' ');
                }
                text.push_str(&tag);
            }
        }
    });
}

fn step_result(ui: &mut egui::Ui, state: StepState, output: &str, error: &str) {
    ui.label(RichText::new(state.label()).color(state_tint(state)).size(crate::theme::ts(11.0)).strong());
    if !error.is_empty() {
        ui.label(RichText::new(error).color(CORAL()).size(crate::theme::ts(11.0)));
    }
    if !output.is_empty() {
        egui::Frame::none().fill(BG_CARD()).rounding(R_INNER).inner_margin(8.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(crate::truncate(output, 1200)).color(CREAM()).size(crate::theme::ts(11.5)));
        });
    }
}

// ------------------------------------------------------------------ runs

fn runs_panel(ui: &mut egui::Ui, app: &mut App, fi: usize) {
    section_label(ui, "runs");
    let is_last = true;
    let Some(run) = app.flows[fi].last_run().cloned() else {
        versions_panel(ui, app, fi);
        ui.label(
            RichText::new("Not run yet. Type what to start with beside Run, then press Run. Click a step to edit it.")
                .color(FOG())
                .size(crate::theme::ts(11.5)),
        );
        return;
    };
    ui.horizontal_wrapped(|ui| {
        chip(ui, None, run.state.label(), run_tint(run.state));
        ui.label(RichText::new(format!("started {}", run.started)).color(DIM()).size(crate::theme::ts(11.0)));
    });
    if !run.result.is_empty() {
        ui.label(RichText::new(&run.result).color(FOG()).size(crate::theme::ts(11.0)));
    }
    for n in &run.notes {
        ui.label(RichText::new(n).color(FOG()).size(crate::theme::ts(11.0)));
    }
    if run.version > 0 {
        ui.label(RichText::new(format!("Used version {}", run.version)).color(DIM()).size(crate::theme::ts(10.5)));
    }
    ui.add_space(6.0);

    let mut approve: Option<(u64, bool)> = None;
    let mut approve_note = String::new();
    let mut retry: Option<u64> = None;
    let mut review_act: Option<(u64, crate::review::Choice)> = None;
    let mut repeat_act: Option<(u64, RepeatChoice)> = None;
    let mut check_act: Option<(u64, Option<bool>)> = None;
    let mut rerun: Option<(u64, bool)> = None;
    let confirm_id = egui::Id::new(("flow_rerun_confirm", run.id));
    let confirming: Option<(u64, bool, Vec<String>)> = ui.data(|d| d.get_temp(confirm_id));
    for sr in &run.steps {
        let Some(step) = run.plan.iter().find(|p| p.id == sr.step_id) else {
            continue;
        };
        egui::Frame::none().fill(BG_CARD()).rounding(R_INNER).inner_margin(8.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                draw(ui.painter(), r, kind_icon(step.kind), kind_tint(step.kind), 0.85);
                ui.label(RichText::new(&step.name).color(CREAM()).size(crate::theme::ts(12.0)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(sr.state.label()).color(state_tint(sr.state)).size(crate::theme::ts(10.5)));
                });
            });
            if sr.reused {
                ui.label(RichText::new("reused from the run before").color(DIM()).size(crate::theme::ts(10.5)));
            }
            if let Some(rr) = &sr.repeat {
                let line = if step.mode == RepeatMode::Each {
                    format!("{} of {} items done \u{00b7} limit {} rounds", rr.results.len(), rr.items.len(), rr.allowed)
                } else if sr.state == StepState::Done {
                    format!("met in round {} of {}", rr.round, rr.allowed)
                } else if rr.judging {
                    format!("round {} of {}: deciding whether it's met", rr.round, rr.allowed)
                } else {
                    format!("round {} of {}", rr.round, rr.allowed)
                };
                ui.label(RichText::new(line).color(CLAY()).size(crate::theme::ts(11.0)));
                if !rr.fix.is_empty() && sr.state != StepState::Done {
                    ui.label(RichText::new(format!("Last time: {}", rr.fix)).color(FOG()).size(crate::theme::ts(11.0)));
                }
                if sr.state == StepState::Approval {
                    ui.label(RichText::new(&rr.why).color(AMBER()).size(crate::theme::ts(11.5)));
                    ui.horizontal_wrapped(|ui| {
                        let more = format!("{} more rounds", step.rounds);
                        if action(ui, Icon::Restore, &more, AMBER(), true).clicked() {
                            repeat_act = Some((sr.step_id, RepeatChoice::More));
                        }
                        let fin = if step.mode == RepeatMode::Each { "Use what's done" } else { "Use the last answer" };
                        if action(ui, Icon::Check, fin, LAUREL(), true).clicked() {
                            repeat_act = Some((sr.step_id, RepeatChoice::Finish));
                        }
                        if action(ui, Icon::Stop, "Stop", CORAL(), true).clicked() {
                            repeat_act = Some((sr.step_id, RepeatChoice::Stop));
                        }
                    });
                }
            }
            if step.kind == StepKind::Check && !sr.note.is_empty() {
                let who = step.agent_id.and_then(|id| app.agent_by_id(id)).map(|a| a.name.clone()).unwrap_or_else(|| "The agent".into());
                let text = if sr.state == StepState::Approval { format!("{who} answered: \u{201c}{}\u{201d}", sr.note) } else { format!("{who}: {}", sr.note) };
                ui.label(RichText::new(text).color(FOG()).size(crate::theme::ts(11.0)));
            }
            if let Some(rr) = &sr.review {
                review_rounds(ui, run.id, sr.step_id, rr, sr.state == StepState::Approval, &mut review_act);
            } else if sr.state == StepState::Approval && step.kind == StepKind::Check {
                ui.horizontal_wrapped(|ui| {
                    if action(ui, Icon::Check, "Take yes", LAUREL(), true).clicked() {
                        check_act = Some((sr.step_id, Some(true)));
                    }
                    if action(ui, Icon::Back, "Take no", AMBER(), true).clicked() {
                        check_act = Some((sr.step_id, Some(false)));
                    }
                    if action(ui, Icon::Stop, "Stop", CORAL(), true).clicked() {
                        check_act = Some((sr.step_id, None));
                    }
                });
            } else if sr.state == StepState::Approval && step.kind == StepKind::Repeat {
                // its choices are above
            } else if sr.state == StepState::Approval {
                ui.label(RichText::new(&step.text).color(CREAM()).size(crate::theme::ts(11.5)));
                let note_id = egui::Id::new(("flow_note", run.id, sr.step_id));
                let mut note: String = ui.data(|d| d.get_temp(note_id)).unwrap_or_default();
                if crate::widgets::add_named_text(ui, egui::TextEdit::multiline(&mut note).hint_text("Your choice or a note for the next steps (optional)").desired_rows(1).desired_width(f32::INFINITY), "Note for the next steps").changed() {
                    ui.data_mut(|d| d.insert_temp(note_id, note.clone()));
                }
                ui.horizontal(|ui| {
                    if action(ui, Icon::Check, "Yes, carry on", LAUREL(), true).clicked() {
                        approve = Some((sr.step_id, true));
                        approve_note = note.clone();
                    }
                    if action(ui, Icon::Cross, "No, stop", CORAL(), true).clicked() {
                        approve = Some((sr.step_id, false));
                    }
                });
            }
            // a repeat's way on is told by its own line above
            if let Some(b) = sr.branch.filter(|_| step.kind != StepKind::Repeat) {
                ui.label(
                    RichText::new(if b { "took the yes path" } else { "took the no path" })
                        .color(if b { LAUREL() } else { CORAL() })
                        .size(crate::theme::ts(10.5)),
                );
            }
            if !sr.error.is_empty() {
                ui.label(RichText::new(&sr.error).color(CORAL()).size(crate::theme::ts(11.0)));
            }
            if !sr.output.is_empty() && step.kind != StepKind::Check && step.kind != StepKind::Approval {
                egui::CollapsingHeader::new(RichText::new("answer").color(FOG()).size(crate::theme::ts(10.5)))
                    .id_salt(("flow_out", run.id, sr.step_id))
                    .default_open(step.kind == StepKind::Output)
                    .show(ui, |ui| {
                        ui.label(RichText::new(crate::truncate(&sr.output, 2000)).color(CREAM()).size(crate::theme::ts(11.5)));
                    });
            }
            if matches!(sr.state, StepState::Failed | StepState::Stopped) && !run.state.open() && ui.small_button("Retry from here").clicked() {
                retry = Some(sr.step_id);
            }
            // a finished or failed run: start again from any step, reusing
            // the answers saved before it
            let inside = crate::flow::repeat_around(&run.plan, &run.links, sr.step_id).is_some();
            if !run.state.open() && is_last && !inside && step.kind.runs() {
                ui.horizontal_wrapped(|ui| {
                    let r = crate::widgets::quiet(ui, "Run again from here");
                    crate::widgets::name_only(ui, &r, &format!("Run again from {}", step.name));
                    if r.clicked() {
                        rerun = Some((sr.step_id, false));
                    }
                    if step.kind != StepKind::Start {
                        let r = crate::widgets::quiet(ui, "Try only this step");
                        crate::widgets::name_only(ui, &r, &format!("Try only {}", step.name));
                        if r.clicked() {
                            rerun = Some((sr.step_id, true));
                        }
                    }
                });
                if let Some((cid, only, changed)) = confirming.as_ref().filter(|c| c.0 == sr.step_id) {
                    ui.label(RichText::new(format!("Changed since this run: {}. Their saved answers come from before the change.", changed.join(", "))).color(AMBER()).size(crate::theme::ts(11.0)));
                    ui.horizontal_wrapped(|ui| {
                        if action(ui, Icon::Play, "Run anyway", AMBER(), true).clicked() {
                            ui.data_mut(|d| d.remove::<(u64, bool, Vec<String>)>(confirm_id));
                            rerun = Some((*cid, *only));
                            ui.data_mut(|d| d.insert_temp(egui::Id::new(("flow_rerun_ok", run.id)), true));
                        }
                        if quiet(ui, "Cancel").clicked() {
                            ui.data_mut(|d| d.remove::<(u64, bool, Vec<String>)>(confirm_id));
                        }
                    });
                }
            }
        });
        ui.add_space(4.0);
    }
    if let Some((id, yes)) = approve {
        app.answer_flow_approval_note(fi, id, yes, &approve_note);
    }
    if let Some((id, c)) = review_act {
        app.answer_review(fi, id, c);
    }
    if let Some(id) = retry {
        app.retry_flow_step(fi, id);
    }
    if let Some((id, c)) = repeat_act {
        app.answer_repeat(fi, id, c);
    }
    if let Some((id, c)) = check_act {
        app.answer_check(fi, id, c);
    }
    if let Some((id, only)) = rerun {
        let ok_id = egui::Id::new(("flow_rerun_ok", run.id));
        let confirmed: bool = ui.data_mut(|d| d.remove_temp::<bool>(ok_id)).unwrap_or(false);
        let changed = app.rerun_changes(fi, id);
        if !changed.is_empty() && !confirmed {
            ui.data_mut(|d| d.insert_temp(confirm_id, (id, only, changed)));
        } else {
            match app.rerun_from(fi, id, only) {
                Ok(()) => app.flow_refused.clear(),
                Err(why) => app.say(why),
            }
        }
    }

    let older: Vec<(String, RunState, u32)> = app.flows[fi].runs.iter().rev().skip(1).map(|r| (r.started.clone(), r.state, r.version)).collect();
    if !older.is_empty() {
        ui.add_space(8.0);
        section_label(ui, "earlier runs");
        for (t, s, v) in older.iter().take(10) {
            let ver = if *v > 0 { format!(" \u{00b7} version {v}") } else { String::new() };
            ui.label(RichText::new(format!("{t} \u{00b7} {}{ver}", s.label())).color(run_tint(*s)).size(crate::theme::ts(11.0)));
        }
    }
    versions_panel(ui, app, fi);
}

/// The versions kept: what changed, a look at one, and restore.
fn versions_panel(ui: &mut egui::Ui, app: &mut App, fi: usize) {
    let vs: Vec<crate::flowshare::FlowVersion> = app.flows[fi].versions.iter().rev().cloned().collect();
    if vs.is_empty() {
        return;
    }
    ui.add_space(10.0);
    section_label(ui, "versions");
    ui.label(RichText::new("Each change you leave for a moment is kept, the last 50.").color(DIM()).size(crate::theme::ts(10.5)));
    let current = vs.first().map(|v| v.n).unwrap_or(0);
    let mut restore: Option<u32> = None;
    let all_id = egui::Id::new(("flow_versions_all", app.flows[fi].id));
    let all: bool = ui.data(|d| d.get_temp(all_id)).unwrap_or(false);
    for v in vs.iter().take(if all { 50 } else { 6 }) {
        // the number and time in the header, what changed wrapped under it
        let head = format!("Version {} \u{00b7} {}", v.n, v.when);
        egui::CollapsingHeader::new(RichText::new(head).color(if v.n == current { CREAM() } else { FOG() }).size(crate::theme::ts(11.0)))
            .id_salt(("flow_ver", app.flows[fi].id, v.n))
            .show(ui, |ui| {
                for st in v.steps.iter().filter(|s| s.kind.runs()) {
                    let who = st.agent_id.and_then(|id| app.agent_by_id(id)).map(|a| format!(" \u{00b7} {}", a.name)).unwrap_or_default();
                    let what = if st.text.trim().is_empty() { String::new() } else { format!(": {}", crate::truncate(st.text.trim(), 90)) };
                    ui.add(egui::Label::new(RichText::new(format!("{} \u{201c}{}\u{201d}{who}{what}", st.kind.label(), st.name)).color(CREAM()).size(crate::theme::ts(11.0))).wrap());
                }
                ui.label(RichText::new(format!("{} links", v.links.len())).color(DIM()).size(crate::theme::ts(10.5)));
                if v.n != current {
                    let r = crate::widgets::quiet(ui, "Restore this version");
                    crate::widgets::name_only(ui, &r, &format!("Restore version {}", v.n));
                    if r.clicked() {
                        restore = Some(v.n);
                    }
                } else {
                    ui.label(RichText::new("This is how it is now.").color(DIM()).size(crate::theme::ts(10.5)));
                }
            });
        ui.horizontal(|ui| {
            ui.add_space(18.0);
            ui.add(egui::Label::new(RichText::new(&v.what).color(DIM()).size(crate::theme::ts(10.5))).wrap());
        });
    }
    if vs.len() > 6 && !all && crate::lessons_ui::soft_link(ui, &format!("Show all {}", vs.len())).clicked() {
        ui.data_mut(|d| d.insert_temp(all_id, true));
    }
    if let Some(n) = restore {
        match app.restore_flow_version(fi, n) {
            Ok(()) => app.say(format!("Restored version {n}; that's kept as a new version")),
            Err(why) => app.say(why),
        }
    }
}
