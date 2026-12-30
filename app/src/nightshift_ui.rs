//! The night shift: set a goal and a deadline, read and change the lead's
//! plan (owner, order and model per task), press Start, watch it, and read
//! the morning report. It takes the house's text panel; the house at
//! evening, with the moon on its arc, fills the rest.

use egui::{RichText, Sense, Ui, Vec2};

use crate::icons::Icon;
use crate::model::App;
use crate::nightshift::{ShiftState, TaskState, MAX_TASKS};
use crate::theme::*;
use crate::widgets::*;


/// Open the window for a room: its live shift, or a new one.
pub fn open(app: &mut App, ci: usize) {
    let Some(c) = app.channels.get(ci) else { return };
    let room = c.id;
    let members = c.members.clone();
    let s = &mut app.shift_setup;
    let live = app.shifts.iter().rev().find(|x| x.room == room && (x.live() || x.ended > crate::mail::now_secs() - 18 * 3600));
    s.view = live.map(|x| x.id);
    if s.room != room || !members.contains(&s.lead) {
        s.room = room;
        s.lead = members.first().copied().unwrap_or(0);
    }
    s.open = true;
}

fn hint(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).color(FOG()).size(ts(12.5))).wrap());
}

/// Where the moon stands while the panel is open: on its arc through a
/// running shift, at its start while one is being set up, and none (day)
/// once the morning report is in.
pub fn scene_moon(app: &App) -> Option<f32> {
    if !app.shift_setup.open {
        return None;
    }
    let shown = app.shift_setup.view.and_then(|id| app.shifts.iter().find(|s| s.id == id));
    match shown {
        None => Some(0.0),
        Some(s) if matches!(s.state, ShiftState::Done | ShiftState::Stopped) => None,
        Some(s) if s.started > 0 => {
            let now = crate::mail::now_secs();
            let span = (s.deadline - s.started).max(1) as f32;
            Some(((now - s.started) as f32 / span).clamp(0.0, 1.0))
        }
        Some(_) => Some(0.0),
    }
}

/// The night shift in the house's text panel: the steps, the money and the
/// buttons on the left, while the house at evening fills the right.
pub fn panel(ui: &mut Ui, app: &mut App) {
    let mut shut = false;
    let room = app.channels.iter().find(|c| c.id == app.shift_setup.room).map(|c| c.name.clone()).unwrap_or_default();
    ui.horizontal(|ui| {
        ui.label(RichText::new("Night shift").color(CREAM()).size(ts(30.0)).family(strong_family()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if crate::icons::icon_button(ui, Icon::Cross, FOG(), 28.0, "Close the night shift").clicked() {
                shut = true;
            }
        });
    });
    let shown = app.shift_setup.view.and_then(|id| app.shifts.iter().position(|s| s.id == id));
    let state = shown.map(|si| app.shifts[si].state);
    // one line under the title: what is happening, in words
    let lead = match shown {
        None => format!("For #{}. Give it a goal before you go to bed.", room.trim_start_matches(['#', ' '])),
        Some(si) => {
            let s = &app.shifts[si];
            let now = crate::mail::now_secs();
            let done = s.count(TaskState::Done);
            match s.state {
                ShiftState::Planning => "The lead is writing the plan.".to_string(),
                ShiftState::Review => format!("Check the plan for #{}, then start it.", room.trim_start_matches(['#', ' '])),
                ShiftState::Running => format!("Working until {}. {} of {} done.", crate::routines::label(s.deadline, now), done, s.tasks.len()),
                ShiftState::Paused => format!("Paused. {}", s.why.clone().unwrap_or_default()),
                ShiftState::Stopped => format!("Stopped. {} of {} done.", done, s.tasks.len()),
                ShiftState::Done => match s.count(TaskState::NeedsYou) {
                    0 => format!("Good morning. {} of {} done.", done, s.tasks.len()),
                    n => format!("Good morning. {} of {} done; {n} need{} you.", done, s.tasks.len(), if n == 1 { "s" } else { "" }),
                },
            }
        }
    };
    let needs = shown.map_or(false, |si| app.shifts[si].state == ShiftState::Done && app.shifts[si].count(TaskState::NeedsYou) > 0);
    ui.add(egui::Label::new(RichText::new(lead).color(if needs { EMBER() } else { FOG() }).size(ts(17.0))).wrap());
    ui.add_space(12.0);
    // the buttons stay in sight below a long plan or report: the foot is
    // measured each frame and the list leaves it exactly that room
    let foot_key = egui::Id::new(("shift_foot", state.map(|x| x as u8)));
    let foot = ui.ctx().data(|d| d.get_temp::<f32>(foot_key)).unwrap_or(ts(15.0) * 5.0);
    egui::ScrollArea::vertical().drag_to_scroll(false).id_salt("shift_body").auto_shrink([false, false]).max_height((ui.available_height() - foot).max(80.0)).show(ui, |ui| {
        crate::widgets::follow_focus(ui);
        ui.set_width(ui.available_width());
        match state {
            None => setup(ui, app),
            Some(ShiftState::Planning) => planning(ui, app, shown.unwrap()),
            Some(ShiftState::Review) => review(ui, app, shown.unwrap()),
            Some(_) => progress(ui, app, shown.unwrap()),
        }
    });
    let top = ui.cursor().top();
    ui.add_space(8.0);
    if state.is_none() {
        setup_footer(ui, app);
    } else if let Some(si) = shown {
        if si < app.shifts.len() {
            match app.shifts[si].state {
                ShiftState::Review => review_footer(ui, app, si),
                ShiftState::Planning => {}
                _ => progress_footer(ui, app, si),
            }
        }
    }
    let used = ui.cursor().top() - top + 4.0;
    if (used - foot).abs() > 0.5 {
        ui.ctx().data_mut(|d| d.insert_temp(foot_key, used));
        ui.ctx().request_discard("the night shift's foot changed height");
    }
    if shut || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.shift_setup.open = false;
    }
}

fn setup(ui: &mut Ui, app: &mut App) {
    section_label(ui, "The goal");
    let goal = ui.add(
        egui::TextEdit::multiline(&mut app.shift_setup.goal)
            .hint_text("e.g. Find three digital products we could sell, with a short case for each")
            .desired_rows(3)
            .desired_width(f32::INFINITY)
            .font(egui::FontId::proportional(ts(14.0))),
    );
    crate::widgets::name_text(ui, &goal, "The goal");
    ui.add_space(12.0);
    let Some(ci) = app.channels.iter().position(|c| c.id == app.shift_setup.room) else { return };
    let members: Vec<(u64, String)> = app.channels[ci].members.iter().filter_map(|m| app.agent_by_id(*m)).filter(|a| !a.archived && a.provider.is_real()).map(|a| (a.id, a.name.clone())).collect();
    if members.is_empty() {
        needs_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            hint(ui, "None of this room's agents runs on a real engine yet. Give one an engine in Edit agent first.");
        });
        return;
    }
    let unpriced: Vec<String> = members.iter().filter(|(id, _)| !app.price_known(*id, "")).map(|(_, n)| n.clone()).collect();
    egui::Grid::new("shift_form").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
        ui.label(RichText::new("Lead").color(CREAM()).size(ts(13.5)));
        let lead = members.iter().find(|(id, _)| *id == app.shift_setup.lead).map(|(_, n)| n.clone()).unwrap_or_else(|| members[0].1.clone());
        let c = egui::ComboBox::from_id_salt("shift_lead").selected_text(RichText::new(lead).size(ts(13.5)).color(CREAM())).width(200.0).show_ui(ui, |ui| {
            for (id, n) in &members {
                ui.selectable_value(&mut app.shift_setup.lead, *id, RichText::new(n).size(ts(13.5)));
            }
        });
        name_only(ui, &c.response, "Lead agent");
        if !members.iter().any(|(id, _)| *id == app.shift_setup.lead) {
            app.shift_setup.lead = members[0].0;
        }
        ui.end_row();
        ui.label(RichText::new("Finish by").color(CREAM()).size(ts(13.5)));
        ui.horizontal(|ui| {
            let s = &mut app.shift_setup;
            ui.add(egui::DragValue::new(&mut s.hour).range(0..=23).custom_formatter(|v, _| format!("{v:02}")));
            ui.label(":");
            ui.add(egui::DragValue::new(&mut s.minute).range(0..=59).speed(5).custom_formatter(|v, _| format!("{v:02}")));
            let now = crate::mail::now_secs();
            let at = crate::nightshift::next_time(now, s.hour, s.minute);
            ui.add(egui::Label::new(RichText::new(format!("{}, {:.0} hours from now", crate::routines::label(at, now), (at - now) as f64 / 3600.0)).color(FOG()).size(ts(12.5))).wrap());
        });
        ui.end_row();
        ui.label(RichText::new("At most").color(CREAM()).size(ts(13.5)));
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut app.shift_setup.max_tasks).range(1..=MAX_TASKS));
            ui.label(RichText::new("tasks").color(FOG()).size(ts(13.0)));
        });
        ui.end_row();
        ui.label(RichText::new("Spend at most").color(CREAM()).size(ts(13.5))).on_hover_text(format!("{}\n\nPlan-based engines (a Claude or ChatGPT plan) count toward the plan's limits rather than costing money; when one hits its limit, the task waits for it to reset or moves to a backup model.", limit_words(&unpriced)));
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut app.shift_setup.max_usd).range(0.1..=200.0).speed(0.1).prefix("US$").fixed_decimals(2));
            ui.label(RichText::new("in all; it pauses there").color(FOG()).size(ts(12.5)));
        });
        ui.end_row();
        if !unpriced.is_empty() {
            ui.label(RichText::new("And at most").color(CREAM()).size(ts(13.5)));
            ui.horizontal(|ui| {
                let mut m = app.shift_setup.max_tokens as f64 / 1_000_000.0;
                if ui.add(egui::DragValue::new(&mut m).range(0.1..=100.0).speed(0.1).fixed_decimals(1).suffix("M")).changed() {
                    app.shift_setup.max_tokens = (m * 1_000_000.0) as u64;
                }
                ui.label(RichText::new("tokens for agents with no known price").color(FOG()).size(ts(12.5)));
            });
            ui.end_row();
        }
    });
    ui.add_space(8.0);
    ui.checkbox(&mut app.shift_setup.second_opinion, RichText::new("Second opinion on every answer").color(CREAM()).size(ts(13.5)))
        .on_hover_text("Another agent in the room, on a different engine where there is one, reads each answer before it goes on the board. It can send one back to be fixed once. Each check is a short extra turn.");
    ui.add_space(8.0);
    ui.add(egui::Label::new(RichText::new("In the morning a report says what's done, what failed and what needs you.").color(FOG()).size(ts(14.0))).wrap());
}

/// "Plan it", below the scrolling form, so it's always in sight.
fn setup_footer(ui: &mut Ui, app: &mut App) {
    let ready = !app.shift_setup.goal.trim().is_empty();
    if crate::creator::primary_button(ui, "Plan it", ready).clicked() {
        let s = app.shift_setup.clone();
        let at = crate::nightshift::next_time(crate::mail::now_secs(), s.hour, s.minute);
        match app.plan_shift(&s.goal, s.room, s.lead, at, s.max_tasks, s.max_usd) {
            Ok(id) => {
                if let Some(x) = app.shifts.iter_mut().find(|x| x.id == id) {
                    x.second_opinion = s.second_opinion;
                    x.max_tokens = s.max_tokens;
                }
                app.shift_setup.view = Some(id);
                app.shift_setup.goal.clear();
            }
            Err(e) => app.say(&e),
        }
    }
}

fn planning(ui: &mut Ui, app: &mut App, si: usize) {
    let s = app.shifts[si].clone();
    let lead = app.agent_by_id(s.lead).map(|a| a.name.clone()).unwrap_or_default();
    ui.horizontal(|ui| {
        ui.add(egui::Spinner::new().size(ts(14.0)).color(AMBER()));
        ui.label(RichText::new(format!("{lead} is planning it")).color(CREAM()).size(ts(15.0)));
    });
    ui.add_space(6.0);
    hint(ui, &format!("\u{201c}{}\u{201d}", crate::truncate(&s.goal, 300)));
    ui.add_space(12.0);
    if quiet(ui, "Cancel").clicked() {
        app.stop_shift(s.id);
        app.shift_setup.view = None;
    }
}

fn review(ui: &mut Ui, app: &mut App, si: usize) {
    let room = app.shifts[si].room;
    hint(ui, &format!("\u{201c}{}\u{201d}", crate::truncate(&app.shifts[si].goal, 300)));
    ui.add_space(10.0);
    if let Some(e) = app.shifts[si].plan_error.clone() {
        needs_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(e).color(CREAM()).size(ts(13.0)));
            hint(ui, "Write the tasks yourself below, or cancel and plan again.");
        });
        ui.add_space(10.0);
    }
    let members: Vec<(u64, String)> = app.channels.iter().find(|c| c.id == room).map(|c| c.members.iter().filter_map(|m| app.agent_by_id(*m)).filter(|a| !a.archived && a.provider.is_real()).map(|a| (a.id, a.name.clone())).collect()).unwrap_or_default();
    section_label(ui, "The plan");
    ui.add_space(4.0);
    let n = app.shifts[si].tasks.len();
    let mut remove: Option<usize> = None;
    for k in 0..n {
        egui::Frame::none().fill(BG_CARD()).rounding(R_INNER).inner_margin(egui::Margin::symmetric(12.0, 10.0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{}", app.shifts[si].tasks[k].n)).color(DIM()).size(ts(13.0)).family(strong_family()));
                let n = app.shifts[si].tasks[k].n;
                // Remove first, at the right; the title takes what's left
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if quiet(ui, "Remove").clicked() {
                        remove = Some(k);
                    }
                    let w = ui.available_width();
                    let t = ui.add(egui::TextEdit::singleline(&mut app.shifts[si].tasks[k].title).desired_width(w).font(egui::FontId::proportional(ts(14.0))));
                    crate::widgets::name_text(ui, &t, &format!("Task {n} title"));
                });
            });
            let n = app.shifts[si].tasks[k].n;
            let d = ui.add(egui::TextEdit::multiline(&mut app.shifts[si].tasks[k].detail).desired_rows(2).desired_width(f32::INFINITY).font(egui::FontId::proportional(ts(12.5))));
            crate::widgets::name_text(ui, &d, &format!("Task {n} details"));
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Owner").color(FOG()).size(ts(12.5)));
                let owner = app.shifts[si].tasks[k].owner;
                let name = members.iter().find(|(id, _)| *id == owner).map(|(_, n)| n.clone()).unwrap_or_else(|| "pick one".into());
                let c = egui::ComboBox::from_id_salt(("shift_owner", k)).selected_text(RichText::new(name).size(ts(13.0)).color(CREAM())).width(130.0).show_ui(ui, |ui| {
                    for (aid, nm) in &members {
                        ui.selectable_value(&mut app.shifts[si].tasks[k].owner, *aid, RichText::new(nm).size(ts(13.0)));
                    }
                });
                name_only(ui, &c.response, &format!("Task {} owner", k + 1));
                ui.add_space(8.0);
                ui.label(RichText::new("Model").color(FOG()).size(ts(12.5)));
                let owner = app.shifts[si].tasks[k].owner;
                let (p, ep, own) = app.agent_by_id(owner).map(|a| (a.provider, a.endpoint, a.on_backup.as_ref().map(|h| h.model.clone()).unwrap_or_else(|| a.model.clone()))).unwrap_or((crate::providers::Provider::Claude, 0, String::new()));
                let mut m = if app.shifts[si].tasks[k].model.is_empty() { own.clone() } else { app.shifts[si].tasks[k].model.clone() };
                if crate::creator::model_picker(ui, app, p, ep, &mut m, &format!("shift_model_{k}"), 190.0) {
                    app.shifts[si].tasks[k].model = if m == own { String::new() } else { m };
                }
                ui.add_space(8.0);
                let earlier: Vec<u32> = (1..app.shifts[si].tasks[k].n).collect();
                if !earlier.is_empty() {
                    ui.label(RichText::new("After").color(FOG()).size(ts(12.5)));
                    for e in earlier {
                        let on = app.shifts[si].tasks[k].after.contains(&e);
                        if chip_click(ui, None, &format!("#{e}"), if on { AMBER() } else { FOG() }, on) {
                            let a = &mut app.shifts[si].tasks[k].after;
                            if on {
                                a.retain(|x| *x != e);
                            } else {
                                a.push(e);
                                a.sort_unstable();
                            }
                        }
                    }
                }
            });
        });
        ui.add_space(6.0);
    }
    if let Some(k) = remove {
        let s = &mut app.shifts[si];
        let gone = s.tasks.remove(k).n;
        // renumber, and drop the removed task from every "after"
        for (j, t) in s.tasks.iter_mut().enumerate() {
            t.after.retain(|x| *x != gone);
            for x in &mut t.after {
                if *x > gone {
                    *x -= 1;
                }
            }
            t.n = j as u32 + 1;
        }
    }
    let s = &app.shifts[si];
    if s.tasks.len() < s.max_tasks && link(ui, if s.tasks.is_empty() { "Add a task" } else { "Add another task" }).clicked() {
        let lead = s.lead;
        let n = s.tasks.len() as u32 + 1;
        app.shifts[si].tasks.push(crate::nightshift::Task {
            n,
            title: String::new(),
            detail: String::new(),
            owner: lead,
            model: String::new(),
            after: Vec::new(),
            note: None,
            job: None,
            state: TaskState::Todo,
            cost: 0.0,
            answer: String::new(),
            error: None,
            tries: 0,
            not_before: 0,
            review: None,
            asked: false,
            verdict: String::new(),
            tokens: 0,
            earlier: 0.0,
            earlier_tokens: 0,
            reserved: 0.0,
            reserved_tokens: 0,
            waiting: None,
        });
    }
}

fn review_footer(ui: &mut Ui, app: &mut App, si: usize) {
    let id = app.shifts[si].id;
    let s = &app.shifts[si];
    let now = crate::mail::now_secs();
    hint(ui, &format!(
        "Start puts {} on the room's board, to be worked through in this order until {}. It pauses if it reaches {}. Planning cost {}.",
        if s.tasks.len() == 1 { "one task".to_string() } else { format!("{} tasks", s.tasks.len()) },
        crate::routines::label(s.deadline, now),
        crate::spend::money(s.max_usd),
        crate::spend::money(s.plan_cost)
    ));
    ui.add_space(10.0);
    let ok = !s.tasks.is_empty() && s.tasks.iter().all(|t| !t.title.trim().is_empty());
    ui.horizontal(|ui| {
        if crate::creator::primary_button(ui, "Start the night shift", ok).clicked() {
            if let Err(e) = app.start_shift(id) {
                app.say(&e);
            }
        }
        ui.add_space(10.0);
        if quiet(ui, "Cancel").clicked() {
            app.stop_shift(id);
            app.shift_setup.view = None;
        }
    });
}

fn progress(ui: &mut Ui, app: &mut App, si: usize) {
    let s = app.shifts[si].clone();
    let ci = app.channels.iter().position(|c| c.id == s.room);
    // what needs the person first, then what failed, then the rest in order
    let mut order: Vec<&crate::nightshift::Task> = s.tasks.iter().collect();
    order.sort_by_key(|t| (!matches!(t.state, TaskState::NeedsYou), !matches!(t.state, TaskState::Failed), t.n));
    for t in order {
        step_row(ui, app, &s, t, ci);
    }
}

/// One step: the owner's face, what it is, and one short line under it
/// (who, and its cost or why it waits). The rest is on hover; a click opens
/// its note on the board, or the chat when it needs you.
fn step_row(ui: &mut Ui, app: &mut App, s: &crate::nightshift::Shift, t: &crate::nightshift::Task, ci: Option<usize>) {
    let owner = app.agent_by_id(t.owner).map(|a| (a.name.clone(), a.seed, a.palette));
    let who = owner.as_ref().map(|o| o.0.clone()).unwrap_or_default();
    let small = match t.state {
        TaskState::Done => format!("{who}, {}", crate::spend::money(t.cost)),
        TaskState::Running => format!("{who}, working"),
        TaskState::NeedsYou => format!("{who} needs you"),
        TaskState::Failed => format!("{who}, didn't finish"),
        TaskState::Skipped => format!("{who}, skipped"),
        TaskState::Todo => {
            let open: Vec<String> = t.after.iter().filter_map(|n| s.tasks.iter().find(|x| x.n == *n && x.state != TaskState::Done)).map(|x| app.agent_by_id(x.owner).map(|a| a.name.clone()).unwrap_or_else(|| format!("#{}", x.n))).collect();
            if open.is_empty() { format!("{who}, next") } else { format!("{who}, waits for {}", open.join(" and ")) }
        }
    };
    let ask = t.state == TaskState::NeedsYou;
    let w = ui.available_width();
    let big = egui::FontId::new(ts(16.0), strong_family());
    let little = egui::FontId::proportional(ts(14.0));
    let title = ui.painter().layout(t.title.clone(), big, if ask { ask_ink() } else { CREAM() }, w - 96.0);
    let line = ui.painter().layout(small.clone(), little, if ask { ask_ink() } else { FOG() }, w - 96.0);
    let h = (title.size().y + line.size().y + 18.0).max(62.0);
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let p = ui.painter();
    if ask {
        p.rect_filled(r, egui::Rounding::same(R_CARD), ask_fill());
    } else if resp.hovered() {
        p.rect_filled(r, egui::Rounding::same(R_CARD), BG_CARD_HI());
    }
    if let Some((_, seed, pal)) = owner {
        let fr = egui::Rect::from_center_size(egui::pos2(r.left() + 28.0, r.center().y), Vec2::splat(44.0));
        crate::home::face(ui, fr, seed, pal, t.state == TaskState::Todo);
    }
    let x = r.left() + 60.0;
    let ty = r.center().y - (title.size().y + line.size().y + 2.0) / 2.0;
    let th = title.size().y;
    p.galley(egui::pos2(x, ty), title, CREAM());
    p.galley(egui::pos2(x, ty + th + 2.0), line, FOG());
    // done: a tick; failed: a cross; running: a small dot that breathes
    let mark = egui::Rect::from_center_size(egui::pos2(r.right() - 20.0, r.center().y), Vec2::splat(20.0));
    match t.state {
        TaskState::Done => crate::icons::draw(p, mark, Icon::Check, LAUREL(), 1.0),
        TaskState::Failed => crate::icons::draw(p, mark, Icon::Cross, CORAL(), 1.0),
        TaskState::Running => {
            p.circle_filled(mark.center(), 5.0, AMBER());
        }
        _ => {}
    }
    // the full answer or error, the model and the note: on hover
    let said = match (t.state, &t.error) {
        (TaskState::Done | TaskState::NeedsYou, _) => crate::truncate(t.answer.lines().find(|l| !l.trim().is_empty()).unwrap_or(""), 240),
        (_, Some(e)) => e.clone(),
        _ => String::new(),
    };
    let more = [
        if said.is_empty() { None } else { Some(said) },
        if t.model.is_empty() { None } else { Some(format!("Model: {}", t.model)) },
        t.note.map(|n| format!("Note #{n} on the board. Click to open it.")),
        if ask { Some("Click to open the chat.".to_string()) } else { None },
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join("\n");
    let state_word = t.state.word();
    crate::widgets::named(ui, &resp, egui::WidgetType::Button, &format!("{}: {}, {small}", state_word, t.title), None);
    let resp = if more.is_empty() { resp } else { resp.on_hover_text(more) };
    if resp.clicked() {
        if ask {
            if let Some(i) = app.agents.iter().position(|a| a.id == t.owner) {
                app.tab = crate::model::Tab_::Agents;
                app.selected = i;
                app.house.in_agent = true;
                app.shift_setup.open = false;
            }
        } else if let (Some(ci), Some(_)) = (ci, t.note) {
            app.tab = crate::model::Tab_::Channels;
            app.house.room_list = false;
            app.selected_channel = ci;
            app.board_open = true;
            app.files_open = false;
            app.shift_setup.open = false;
        }
    }
    ui.add_space(4.0);
}

/// Spent, set aside for what's running, and left: one line and one bar.
fn money(ui: &mut Ui, s: &crate::nightshift::Shift) {
    let (held, _) = s.reserved();
    let spent = s.spent();
    let words = if s.max_usd > 0.0 {
        format!("{} spent, {} set aside, {} left", crate::spend::money(spent), crate::spend::money(held), crate::spend::money((s.max_usd - spent - held).max(0.0)))
    } else {
        format!("{} spent", crate::spend::money(spent))
    };
    ui.label(RichText::new(words).color(CREAM()).size(ts(15.0)));
    if s.max_usd > 0.0 {
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 8.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(r, 4.0, BG_CARD_HI());
        let a = (spent / s.max_usd).clamp(0.0, 1.0) as f32;
        let b = ((spent + held) / s.max_usd).clamp(0.0, 1.0) as f32;
        p.rect_filled(egui::Rect::from_min_size(r.min, Vec2::new(r.width() * b, r.height())), 4.0, AMBER().gamma_multiply(0.45));
        p.rect_filled(egui::Rect::from_min_size(r.min, Vec2::new(r.width() * a, r.height())), 4.0, AMBER());
    }
    ui.add_space(10.0);
}

fn progress_footer(ui: &mut Ui, app: &mut App, si: usize) {
    let s = app.shifts[si].clone();
    if matches!(s.state, ShiftState::Running | ShiftState::Paused) {
        money(ui, &s);
    }
    ui.horizontal_wrapped(|ui| match s.state {
        ShiftState::Running => {
            if crate::home::pill(ui, "Pause", AMBER(), on_accent()).on_hover_text("Nothing new starts; what's running finishes").clicked() {
                app.pause_shift(s.id, Some("You paused it.".into()));
            }
            if crate::home::pill(ui, "Stop for tonight", BG_CARD_HI(), CREAM()).on_hover_text("Stop what's running and write the report now").clicked() {
                app.stop_shift(s.id);
            }
        }
        ShiftState::Paused => {
            let over = s.max_usd > 0.0 && s.spent() >= s.max_usd;
            let r = crate::home::pill(ui, "Resume", AMBER(), on_accent());
            let r = if over { r.on_hover_text("Resume raises the limit by half.") } else { r };
            if r.clicked() {
                if over {
                    app.shifts[si].max_usd = (s.spent() * 1.5).max(s.max_usd + 1.0);
                }
                app.resume_shift(s.id);
            }
            if crate::home::pill(ui, "Stop for tonight", BG_CARD_HI(), CREAM()).clicked() {
                app.stop_shift(s.id);
            }
        }
        _ => {
            ui.label(RichText::new(format!("{} spent in all", crate::spend::money(s.spent()))).color(FOG()).size(ts(15.0)));
            ui.end_row();
            if crate::home::pill(ui, "Plan another night shift", BG_CARD_HI(), CREAM()).clicked() {
                app.shift_setup.view = None;
            }
        }
    });
}

/// How exact the limit is, said plainly on the setup screen.
pub fn limit_words(unpriced: &[String]) -> String {
    let mut s = "Before each task starts, Rookery holds back what it is likely to cost (from that agent's recent runs, or a cautious guess), and starts it only if that fits under the limit. Claude runs are also stopped at their share. A task can still cost more than guessed, so the total can go a little over, by at most what the tasks running at that moment go past their guesses; then it pauses.".to_string();
    if !unpriced.is_empty() {
        s.push_str(&format!(" {} {} no known price, so {} counted in tokens against the token limit instead of dollars.", unpriced.join(", "), if unpriced.len() == 1 { "has" } else { "have" }, if unpriced.len() == 1 { "its runs are" } else { "their runs are" }));
    }
    s
}
