// Rookery — the Schedule page: routines that start an agent task or a
// workflow at set times, while Rookery is open.

use egui::{Align, Layout, RichText, Sense, Vec2};

use crate::icons::Icon;
use crate::model::{App, Routine};
use crate::routines::{self, Repeat, When, DAYS, MIN_EVERY};
use crate::theme::*;
use crate::widgets::*;

pub fn screen(ui: &mut egui::Ui, app: &mut App) {
    egui::ScrollArea::vertical().drag_to_scroll(false).id_salt("schedule").auto_shrink([false, false]).show(ui, |ui| { crate::widgets::follow_focus(ui);
        let now = routines::now();
        let tm = routines::local(now);
        let title = format!("{}, {}", routines::DAYS[(tm.wday as usize) % 7], tm.mday);
        let on = app.routines.iter().filter(|r| r.enabled).count();
        let lead = match (app.routines.len(), on) {
            (0, _) => "Nothing is set to start on its own yet.".to_string(),
            (n, 0) => format!("{n} routine{}, all turned off.", if n == 1 { "" } else { "s" }),
            (n, k) => format!("{k} of {n} routine{} turned on. They run while Rookery is open.", if n == 1 { "" } else { "s" }),
        };
        ui.horizontal(|ui| {
            ui.vertical(|ui| page_header(ui, &title, &lead));
            ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                if app.routine_form.is_none() && action(ui, Icon::Plus, "New routine", AMBER(), true).on_hover_text("Start an agent task or a workflow at set times, when a file arrives, or when a script calls it. A time missed while Rookery was closed is skipped; turn on Routines while closed in Settings for timed ones.").clicked() {
                    app.seed_counter += 1;
                    let agent = app.agents.iter().find(|a| a.provider.is_real() && !a.archived).map(|a| a.id).unwrap_or(0);
                    app.routine_form = Some(Routine::blank(app.seed_counter, agent));
                }
            });
        });
        if app.routine_form.is_some() {
            ui.add_space(6.0);
            form(ui, app);
        }
        ui.add_space(10.0);

        if app.routines.is_empty() && app.routine_form.is_none() {
            crate::teach::schedule(ui, app);
            return;
        }
        day(ui, app, now);
        ui.add_space(26.0);
        ui.label(RichText::new("All routines").color(CREAM()).size(ts(20.0)).family(crate::theme::strong_family()));
        ui.add_space(6.0);
        let ids: Vec<u64> = app.routines.iter().map(|r| r.id).collect();
        for id in ids {
            row(ui, app, id);
        }
    });
}

/// Today, as a day: every time a routine starts between midnight and
/// midnight, earlier ones greyed, a "now" line where the clock is. Routines
/// that fire every few minutes, or on a file or a call, get one line each
/// instead of a time.
fn day(ui: &mut egui::Ui, app: &mut App, now: i64) {
    let tm = routines::local(now);
    let start = routines::make_local(tm.year, tm.mon, tm.mday, 0, 0);
    let end = routines::make_local(tm.year, tm.mon, tm.mday + 1, 0, 0);
    let mut slots: Vec<(i64, u64)> = Vec::new();
    let mut all_day: Vec<(String, u64)> = Vec::new();
    for r in app.routines.iter().filter(|r| r.enabled) {
        if r.on != crate::triggers::Trigger::Time {
            let rooms: Vec<(u64, String)> = app.channels.iter().map(|c| (c.id, c.name.clone())).collect();
            let when = crate::eventwatch::describe(&r.on, &rooms);
            all_day.push((when, r.id));
            continue;
        }
        if let Repeat::EveryMinutes(n) = r.when.repeat {
            if n < 60 {
                all_day.push((r.when.label(), r.id));
                continue;
            }
        }
        let mut t = r.when.next_after(start - 1, 0);
        let mut k = 0;
        while t < end && k < 24 {
            slots.push((t, r.id));
            t = r.when.next_after(t, t);
            k += 1;
        }
    }
    slots.sort();
    if slots.is_empty() && all_day.is_empty() {
        ui.label(RichText::new("Nothing starts today.").color(FOG()).size(ts(15.0)));
        return;
    }
    let w = ui.available_width().min(760.0);
    let mut drew_now = false;
    let now_line = |ui: &mut egui::Ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 22.0), Sense::hover());
        let p = ui.painter();
        let y = rect.center().y;
        let g = p.layout_no_wrap(format!("{:02}:{:02}", routines::local(now).hour, routines::local(now).min), egui::FontId::new(ts(14.0), crate::theme::strong_family()), CORAL());
        p.galley(egui::Pos2::new(rect.left(), y - g.size().y / 2.0), g, CORAL());
        p.circle_filled(egui::Pos2::new(rect.left() + 74.0, y), 4.0, CORAL());
        p.hline((rect.left() + 74.0)..=rect.right(), y, egui::Stroke::new(1.5_f32, CORAL()));
        name_text(ui, &ui.interact(rect, ui.id().with("now_line"), Sense::hover()), "Now");
    };
    for (t, id) in &slots {
        if !drew_now && *t > now {
            now_line(ui);
            drew_now = true;
        }
        slot(ui, app, w, &{
            let a = routines::local(*t);
            format!("{:02}:{:02}", a.hour, a.min)
        }, *id, *t <= now);
    }
    if !drew_now && !slots.is_empty() {
        now_line(ui);
    }
    if !all_day.is_empty() {
        ui.add_space(10.0);
        ui.label(RichText::new("All day").color(FOG()).size(ts(14.0)));
        for (when, id) in &all_day {
            slot(ui, app, w, when, *id, false);
        }
    }
}

/// One start in the day: the time, the face (or a workflow mark), what runs.
fn slot(ui: &mut egui::Ui, app: &mut App, w: f32, when: &str, id: u64, past: bool) {
    let Some(r) = app.routines.iter().find(|r| r.id == id).cloned() else { return };
    let target = target_name(app, &r);
    let avatar = if r.flow_id.is_none() { app.agent_by_id(r.agent_id).map(|a| (a.seed, a.palette)) } else { None };
    let name = if r.name.trim().is_empty() { "Untitled routine".to_string() } else { r.name.clone() };
    let h = ts(15.0) * 2.0 + 20.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    if resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(rect, 8.0, BG_CARD());
    }
    let mut p = ui.painter().clone();
    if past {
        p.set_opacity(0.55);
    }
    let ink = CREAM();
    let tg = p.layout(when.to_string(), egui::FontId::new(ts(15.0), crate::theme::strong_family()), CREAM(), 66.0);
    p.galley(egui::Pos2::new(rect.left() + 2.0, rect.top() + 10.0), tg, ink);
    let fr = egui::Rect::from_min_size(egui::Pos2::new(rect.left() + 82.0, rect.center().y - 16.0), Vec2::splat(32.0));
    match avatar {
        Some((seed, pal)) => crate::home::face(ui, fr, seed, pal, past),
        None => tile_at(ui, fr, Icon::Spark, FOG()),
    }
    let x = rect.left() + 126.0;
    let ng = p.layout_no_wrap(name.clone(), egui::FontId::new(ts(15.0), crate::theme::strong_family()), ink);
    let ny = rect.top() + 9.0;
    let nh = ng.size().y;
    p.galley(egui::Pos2::new(x, ny), ng, ink);
    let sg = p.layout(target.clone(), text_font(14.0), FOG(), (rect.right() - x - 8.0).max(40.0));
    p.galley(egui::Pos2::new(x, ny + nh + 2.0), sg, FOG());
    let tip = if r.last_run.is_empty() { format!("{name}: {}. Click to change it.", r.when.label()) } else { format!("{name}: {}. Last run {}. Click to change it.", r.when.label(), r.last_run) };
    let resp = resp.on_hover_text(tip);
    named(ui, &resp, egui::WidgetType::Button, &format!("{when}, {name}, {target}{}", if past { ", done for today" } else { "" }), None);
    if resp.clicked() {
        app.routine_form = Some(r);
    }
}

fn target_name(app: &App, r: &Routine) -> String {
    match r.flow_id {
        Some(fid) => app
            .flows
            .iter()
            .find(|f| f.id == fid)
            .map(|f| format!("Workflow \u{00b7} {}", f.name))
            .unwrap_or_else(|| "a deleted workflow".into()),
        None => app.agent_by_id(r.agent_id).map(|a| a.name.clone()).unwrap_or_else(|| "a deleted agent".into()),
    }
}

fn row(ui: &mut egui::Ui, app: &mut App, id: u64) {
    let Some(r) = app.routines.iter().find(|r| r.id == id).cloned() else { return };
    let target = target_name(app, &r);
    let avatar = if r.flow_id.is_none() { app.agent_by_id(r.agent_id).map(|a| (a.seed, a.palette)) } else { None };
    let now = routines::now();
    let top = ui.cursor().top();
    ui.painter().hline(ui.max_rect().x_range(), top, egui::Stroke::new(1.0_f32, BG_CARD_HI()));
    let row_rect = egui::Rect::from_min_size(egui::Pos2::new(ui.max_rect().left(), top), Vec2::new(ui.available_width(), ts(15.0) * 2.0 + 24.0));
    ui.add_space(10.0);
    ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), ts(15.0) * 2.0 + 14.0), Layout::left_to_right(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
        match avatar {
            Some((seed, pal)) => crate::home::face(ui, rect, seed, pal, !r.enabled),
            None => tile_at(ui, rect, Icon::Spark, FOG()),
        }
        let when = match &r.on {
            crate::triggers::Trigger::Time => r.when.label(),
            other => {
                let rooms: Vec<(u64, String)> = app.channels.iter().map(|c| (c.id, c.name.clone())).collect();
                crate::eventwatch::describe(other, &rooms)
            }
        };
        let next = if r.enabled && r.on != crate::triggers::Trigger::Time {
            "watching".to_string()
        } else if r.enabled && r.next_due > 0 {
            format!("next {}", routines::label(r.next_due, now))
        } else {
            "turned off".to_string()
        };
        let text_w = (ui.available_width() - 260.0).max(160.0);
        ui.allocate_ui_with_layout(Vec2::new(text_w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let name = if r.name.trim().is_empty() { "Untitled routine" } else { r.name.as_str() };
            ui.add(egui::Label::new(RichText::new(name).color(if r.enabled { CREAM() } else { FOG() }).size(ts(15.0)).family(crate::theme::strong_family())).truncate());
            let small = ui.add(egui::Label::new(RichText::new(format!("{when}, {target}")).color(FOG()).size(ts(14.0))).truncate());
            let mut tip = format!("{when}, {target}. {next}.");
            if !r.last_run.is_empty() {
                tip.push_str(&format!(" Last run {}{}.", r.last_run, if r.last_ok { "" } else { ", and it failed" }));
            }
            if small.hovered() {
                small.on_hover_text(tip);
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let mut on = r.enabled;
            if switch(ui, &mut on, LAUREL(), &format!("{} on", r.name)).on_hover_text("Turn on or off").clicked() {
                app.set_routine_enabled(id, on);
            }
            if app.confirm_routine_delete == Some(id) {
                if quiet(ui, "keep it").clicked() {
                    app.confirm_routine_delete = None;
                }
                if action(ui, Icon::Cross, "Delete", CORAL(), true).clicked() {
                    app.delete_routine(id);
                    app.confirm_routine_delete = None;
                }
                return;
            }
            hover_actions(ui, row_rect, ("routine", id), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if crate::icons::icon_button(ui, Icon::Cross, FOG(), 28.0, &format!("Delete {}", r.name)).clicked() {
                    app.confirm_routine_delete = Some(id);
                }
                if crate::icons::icon_button(ui, Icon::Quill, FOG(), 28.0, &format!("Change {}", r.name)).clicked() {
                    app.routine_form = Some(r.clone());
                }
                if crate::icons::icon_button(ui, Icon::Play, FOG(), 28.0, &format!("Run {} now", r.name)).clicked() {
                    app.run_routine(id);
                }
            });
        });
    });
    ui.add_space(10.0);
}

fn form(ui: &mut egui::Ui, app: &mut App) {
    let agents: Vec<(u64, String)> = app
        .agents
        .iter()
        .filter(|a| !a.archived && a.provider.is_real())
        .map(|a| (a.id, a.name.clone()))
        .collect();
    let flows: Vec<(u64, String)> = app.flows.iter().map(|f| (f.id, f.name.clone())).collect();
    let rooms: Vec<(u64, String)> = app.channels.iter().filter(|c| !c.archived).map(|c| (c.id, c.name.clone())).collect();
    let github_ready = app.connectors.iter().any(|c| c.from == "github");
    let has_mail = app.has_mail_addon();
    let editing = app.routine_form.as_ref().map(|f| app.routines.iter().any(|r| r.id == f.id)).unwrap_or(false);
    let hook_port = app.hook_port;
    let mut save = false;
    let mut cancel = false;
    let Some(f) = app.routine_form.as_mut() else { return };

    egui::Frame::none().fill(BG_DEEP()).rounding(R_CARD).inner_margin(egui::Margin::same(16.0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(if editing { "Edit routine" } else { "New routine" }).color(CREAM()).size(crate::theme::ts(13.0)).family(crate::theme::strong_family()).strong());
        ui.add_space(6.0);
        egui::Grid::new("routine_form").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
            ui.label(RichText::new("Name").color(FOG()));
            crate::widgets::add_named_text(ui, egui::TextEdit::singleline(&mut f.name).hint_text("Morning inbox sweep").desired_width(320.0), "Routine name");
            ui.end_row();

            ui.label(RichText::new("Starts").color(FOG()));
            ui.horizontal(|ui| {
                let mut is_flow = f.flow_id.is_some();
                if ui.radio_value(&mut is_flow, false, "An agent task").clicked() {
                    f.flow_id = None;
                }
                if ui.radio_value(&mut is_flow, true, "A workflow").clicked() && f.flow_id.is_none() {
                    f.flow_id = Some(flows.first().map(|x| x.0).unwrap_or(0));
                }
            });
            ui.end_row();

            match f.flow_id {
                None => {
                    ui.label(RichText::new("Agent").color(FOG()));
                    let cur = agents
                        .iter()
                        .find(|a| a.0 == f.agent_id)
                        .map(|a| a.1.clone())
                        .unwrap_or_else(|| "Pick an agent".into());
                    { let combo_shown = egui::ComboBox::from_id_salt("routine_agent").selected_text(cur).width(320.0).show_ui(ui, |ui| {
                        for (id, n) in &agents {
                            ui.selectable_value(&mut f.agent_id, *id, n);
                        }
                    }); crate::widgets::name_only(ui, &combo_shown.response, "Agent"); combo_shown };
                    ui.end_row();
                    ui.label(RichText::new("Task").color(FOG()));
                    crate::widgets::add_named_text(ui, 
                        egui::TextEdit::multiline(&mut f.task)
                            .hint_text("What the agent should do each time")
                            .desired_rows(3)
                            .desired_width(320.0), "Task");
                    ui.end_row();
                }
                Some(_) => {
                    ui.label(RichText::new("Workflow").color(FOG()));
                    let cur = flows
                        .iter()
                        .find(|x| Some(x.0) == f.flow_id)
                        .map(|x| x.1.clone())
                        .unwrap_or_else(|| "Pick a workflow".into());
                    { let combo_shown = egui::ComboBox::from_id_salt("routine_flow").selected_text(cur).width(320.0).show_ui(ui, |ui| {
                        for (id, n) in &flows {
                            ui.selectable_value(&mut f.flow_id, Some(*id), n);
                        }
                    }); crate::widgets::name_only(ui, &combo_shown.response, "Workflow"); combo_shown };
                    ui.end_row();
                    ui.label(RichText::new("Start with").color(FOG()));
                    crate::widgets::add_named_text(ui, egui::TextEdit::singleline(&mut f.task).hint_text("becomes {{start}}").desired_width(320.0), "Start text");
                    ui.end_row();
                }
            }

            ui.label(RichText::new("Runs").color(FOG()));
            // a column, so the choices can wrap to a second line and the
            // row grows with them
            ui.vertical(|ui| {
                use crate::triggers::Trigger;
                let kind = match f.on { Trigger::Time => 0, Trigger::NewFile(_) => 1, Trigger::Webhook(_) => 2, Trigger::RoomMessage { .. } => 3, Trigger::GitHub { .. } => 4, Trigger::Mail { .. } => 5 };
                let mut k = kind;
                ui.horizontal_wrapped(|ui| {
                    ui.radio_value(&mut k, 0, "On a schedule");
                    ui.radio_value(&mut k, 1, "When a file arrives");
                    ui.radio_value(&mut k, 3, "When a room gets a message");
                    ui.radio_value(&mut k, 4, "On GitHub");
                    ui.radio_value(&mut k, 5, "When mail arrives");
                    ui.radio_value(&mut k, 2, "When called (webhook)");
                });
                if k != kind {
                    f.on = match k {
                        1 => Trigger::NewFile("~/Downloads".into()),
                        2 => Trigger::Webhook(crate::bridge::new_token()),
                        3 => Trigger::RoomMessage { room: rooms.first().map(|r| r.0).unwrap_or(0), words: String::new(), from: String::new() },
                        4 => Trigger::GitHub { repo: String::new(), event: crate::eventwatch::GhEvent::NewIssue },
                        5 => Trigger::Mail { from: String::new(), words: String::new() },
                        _ => Trigger::Time,
                    };
                }
            });
            ui.end_row();

            match &mut f.on {
                crate::triggers::Trigger::Time => {
                    ui.label(RichText::new("When").color(FOG()));
                    ui.horizontal(|ui| when_editor(ui, &mut f.when));
                    ui.end_row();
                }
                crate::triggers::Trigger::NewFile(folder) => {
                    ui.label(RichText::new("Folder").color(FOG()));
                    ui.horizontal(|ui| {
                        crate::widgets::add_named_text(ui, egui::TextEdit::singleline(folder).desired_width(250.0), "Folder to watch");
                        if quiet(ui, "choose\u{2026}").clicked() {
                            if let Some(d) = rfd::FileDialog::new().set_title("Watch this folder for new files").pick_folder() {
                                *folder = d.display().to_string();
                            }
                        }
                    });
                    ui.end_row();
                    ui.label("");
                    ui.add(egui::Label::new(RichText::new("Each new file starts it once, with the file's path. Files already there don't count. Only while Rookery is open.").color(DIM()).size(crate::theme::ts(11.0))).wrap());
                    ui.end_row();
                }
                crate::triggers::Trigger::RoomMessage { room, words, from } => {
                    ui.label(RichText::new("Room").color(FOG()));
                    let cur = rooms.iter().find(|r| r.0 == *room).map(|r| format!("#{}", r.1)).unwrap_or_else(|| "Pick a room".into());
                    let c = egui::ComboBox::from_id_salt("routine_room").selected_text(cur).width(250.0).show_ui(ui, |ui| {
                        for (id, n) in &rooms {
                            ui.selectable_value(room, *id, format!("#{n}"));
                        }
                    });
                    crate::widgets::name_only(ui, &c.response, "Room to watch");
                    ui.end_row();
                    ui.label(RichText::new("With words").color(FOG()));
                    crate::widgets::add_named_text(ui, egui::TextEdit::singleline(words).hint_text("any message (or: urgent, invoice)").desired_width(250.0), "Only messages with one of these words");
                    ui.end_row();
                    ui.label(RichText::new("From").color(FOG()));
                    crate::widgets::add_named_text(ui, egui::TextEdit::singleline(from).hint_text("anyone").desired_width(250.0), "Only messages from").on_hover_text("Leave empty for anyone, or write you, or an agent's name");
                    ui.end_row();
                    ui.label("");
                    ui.add(egui::Label::new(RichText::new("Messages that arrive close together start it once, together. It never starts from what a workflow or routine posted, or from its own agents. Only while Rookery is open.").color(DIM()).size(crate::theme::ts(11.0))).wrap());
                    ui.end_row();
                }
                crate::triggers::Trigger::GitHub { repo, event } => {
                    ui.label(RichText::new("Repository").color(FOG()));
                    crate::widgets::add_named_text(ui, egui::TextEdit::singleline(repo).hint_text("owner/name").desired_width(250.0), "GitHub repository, owner slash name");
                    ui.end_row();
                    ui.label(RichText::new("On").color(FOG()));
                    let c = egui::ComboBox::from_id_salt("routine_gh_event").selected_text(event.label()).width(250.0).show_ui(ui, |ui| {
                        for e in crate::eventwatch::GhEvent::ALL {
                            ui.selectable_value(event, e, e.label());
                        }
                    });
                    crate::widgets::name_only(ui, &c.response, "GitHub event");
                    ui.end_row();
                    ui.label("");
                    let note = if github_ready {
                        "Rookery asks GitHub about once a minute, with the token you saved for the GitHub connector. Only what's new after you switch it on counts. Several at once start it once, together. Only while Rookery is open."
                    } else {
                        "Public repositories work as they are. For a private one, add GitHub in Library, Add-ons, with a token that can read it. Rookery asks about once a minute, only while it's open."
                    };
                    ui.add(egui::Label::new(RichText::new(note).color(DIM()).size(crate::theme::ts(11.0))).wrap());
                    ui.end_row();
                }
                crate::triggers::Trigger::Mail { from, words } => {
                    ui.label(RichText::new("From").color(FOG()));
                    crate::widgets::add_named_text(ui, egui::TextEdit::singleline(from).hint_text("anyone").desired_width(250.0), "Only mail from").on_hover_text("Leave empty for anyone, or write an address or a name: dana@example.com, Sam");
                    ui.end_row();
                    ui.label(RichText::new("With words").color(FOG()));
                    crate::widgets::add_named_text(ui, egui::TextEdit::singleline(words).hint_text("any mail (or: invoice, urgent)").desired_width(250.0), "Only mail with one of these words");
                    ui.end_row();
                    ui.label("");
                    let note = if has_mail {
                        "Rookery looks at your Gmail inbox about once a minute; unread mail stays unread. Mail that was there before doesn't count, nor does mail Rookery sent. Several at once start it once, together. Only while Rookery is open."
                    } else {
                        "This needs the Gmail add-on (the simple one, with an app password). Add it in Library, Add-ons."
                    };
                    ui.add(egui::Label::new(RichText::new(note).color(DIM()).size(crate::theme::ts(11.0))).wrap());
                    ui.end_row();
                }
                crate::triggers::Trigger::Webhook(token) => {
                    let port = if app_port_known(hook_port) { hook_port } else { crate::triggers::PORTS.start().to_owned() };
                    let url = crate::triggers::url(port, token);
                    ui.label(RichText::new("Address").color(FOG()));
                    ui.horizontal(|ui| {
                        ui.add(egui::Label::new(RichText::new(&url).monospace().color(LAUREL()).size(crate::theme::ts(11.0))).truncate());
                        if quiet(ui, "copy").clicked() {
                            ui.ctx().copy_text(url.clone());
                        }
                    });
                    ui.end_row();
                    ui.label("");
                    ui.add(egui::Label::new(RichText::new("POST to it from this Mac (a script, a shortcut): what you send goes along with the task. Only this Mac can reach it. Only while Rookery is open.").color(DIM()).size(crate::theme::ts(11.0))).wrap());
                    ui.end_row();
                }
            }
        });

        let problem = if f.name.trim().is_empty() {
            Some("Give it a name.")
        } else if f.flow_id.is_none() && !agents.iter().any(|a| a.0 == f.agent_id) {
            Some("Pick an agent that runs on Claude, Codex or a key provider.")
        } else if f.flow_id.is_none() && f.task.trim().is_empty() {
            Some("Write the task.")
        } else if f.flow_id.is_some() && !flows.iter().any(|x| Some(x.0) == f.flow_id) {
            Some("Pick a workflow. Make one on the Workflows page first.")
        } else if matches!(&f.on, crate::triggers::Trigger::NewFile(d) if !crate::engines::expand_home(d).is_dir()) {
            Some("Pick a folder that's there.")
        } else if matches!(&f.on, crate::triggers::Trigger::RoomMessage { room, .. } if !rooms.iter().any(|r| r.0 == *room)) {
            Some("Pick a room to watch.")
        } else if matches!(&f.on, crate::triggers::Trigger::GitHub { repo, .. } if !crate::eventwatch::repo_ok(repo)) {
            Some("Write the repository as owner/name.")
        } else {
            None
        };
        ui.add_space(6.0);
        // what's missing is a calm hint on a form that was just opened, and
        // only turns red once the person has changed something
        let seen_id = egui::Id::new(("routine_form_opened", f.id));
        let now_json = serde_json::to_string(&*f).unwrap_or_default();
        let opened: String = ui.data_mut(|d| d.get_temp_mut_or_insert_with(seen_id, || now_json.clone()).clone());
        let touched = editing || opened != now_json;
        match problem {
            Some(p) => {
                ui.label(RichText::new(if touched { p.to_string() } else { format!("To save: {}{}", p[..1].to_lowercase(), &p[1..]) }).color(if touched { CORAL() } else { FOG() }).size(crate::theme::ts(11.0)));
            }
            None if f.on == crate::triggers::Trigger::Time => {
                let t = routines::now();
                ui.label(RichText::new(format!("First run {}", routines::label(f.when.next_after(t, 0), t))).color(LAUREL()).size(crate::theme::ts(11.0)));
            }
            None => {}
        }
        ui.horizontal(|ui| {
            if action(ui, Icon::Check, if editing { "Save changes" } else { "Save routine" }, AMBER(), problem.is_none()).clicked() {
                save = true;
            }
            if quiet(ui, "Cancel").clicked() {
                cancel = true;
            }
        });
    });
    if save {
        if let Some(r) = app.routine_form.take() {
            app.save_routine(r);
            app.say("Routine saved");
        }
    }
    if cancel {
        app.routine_form = None;
    }
}

fn app_port_known(p: u16) -> bool {
    p != 0
}

fn when_editor(ui: &mut egui::Ui, w: &mut When) {
    let kinds: [(&str, Repeat); 6] = [
        ("Every few minutes", Repeat::EveryMinutes(30)),
        ("Every hour", Repeat::Hourly),
        ("Every day", Repeat::Daily),
        ("Weekdays", Repeat::Weekdays),
        ("Once a week", Repeat::Weekly(1)),
        ("Once a month (the 1st)", Repeat::Monthly),
    ];
    let same = |a: Repeat, b: Repeat| std::mem::discriminant(&a) == std::mem::discriminant(&b);
    let cur = kinds.iter().find(|k| same(k.1, w.repeat)).map(|k| k.0).unwrap_or("Every day");
    { let combo_shown = egui::ComboBox::from_id_salt("routine_repeat").selected_text(cur).width(170.0).show_ui(ui, |ui| {
        for (label, k) in kinds {
            if ui.selectable_label(same(k, w.repeat), label).clicked() && !same(k, w.repeat) {
                w.repeat = k;
            }
        }
    }); crate::widgets::name_only(ui, &combo_shown.response, "Repeats"); combo_shown };
    match &mut w.repeat {
        Repeat::EveryMinutes(n) => {
            ui.label("every");
            ui.add(egui::DragValue::new(n).range(MIN_EVERY..=1440).speed(1.0));
            ui.label("minutes");
        }
        Repeat::Hourly => {
            ui.label("at minute");
            ui.add(egui::DragValue::new(&mut w.minute).range(0..=59));
        }
        Repeat::Weekly(d) => {
            { let combo_shown = egui::ComboBox::from_id_salt("routine_day").selected_text(DAYS[(*d as usize) % 7]).width(110.0).show_ui(ui, |ui| {
                for (i, name) in DAYS.iter().enumerate() {
                    ui.selectable_value(d, i as u8, *name);
                }
            }); crate::widgets::name_only(ui, &combo_shown.response, "Day"); combo_shown };
            time(ui, &mut w.hour, &mut w.minute);
        }
        _ => time(ui, &mut w.hour, &mut w.minute),
    }
}

fn time(ui: &mut egui::Ui, h: &mut u8, m: &mut u8) {
    ui.label("at");
    ui.add(egui::DragValue::new(h).range(0..=23).custom_formatter(|v, _| format!("{:02}", v as u8)));
    ui.label(":");
    ui.add(egui::DragValue::new(m).range(0..=59).custom_formatter(|v, _| format!("{:02}", v as u8)));
}
