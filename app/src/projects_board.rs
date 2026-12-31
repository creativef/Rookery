//! A project under way: its dashboard, what needs the person, the finished
//! report, and the sheets over them. The page itself is in projects_ui.rs.

use std::collections::HashSet;
use std::path::PathBuf;

use egui::{Color32, Rect, RichText, Sense, Stroke, Ui, Vec2};

use crate::home::{button, pill};
use crate::icons::{icon_button, Icon};
use crate::model::{App, Tab_};
use crate::project_run::{Fill, Reply};
use crate::projects::*;
use crate::projects_ui::*;
use crate::theme::*;
use crate::widgets::*;

// ------------------------------------------------------------ the dashboard

pub(crate) fn dashboard(ui: &mut Ui, app: &mut App, st: &mut Page, p: &Project) {
    let chief = app.name_of(p.chief);
    let key = format!("dash{}", st.tab as u8);
    scrolled(ui, &key, |ui| {
        back(ui, st);
        let paused = p.state == State::Paused;
        let word = if paused { "Carry on" } else { "Pause" };
        // a stop for another reason has its own card, with its own way on
        let shows = p.state != State::Reporting && matches!(p.pause, None | Some(Pause::You));
        let bw = 72.0 + 12.0 + if shows { strong_width(ui, word, 15.5) + 36.0 + 10.0 } else { 0.0 };
        ui.horizontal(|ui| {
            let w = ui.available_width() - bw;
            block(ui, w, |ui| say(ui, strong(&p.name, 30.0, CREAM())));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                more_menu(ui, app, st, p);
                if shows {
                    let r = pill(ui, word, if paused { AMBER() } else { BG_CARD_HI() }, if paused { on_accent() } else { CREAM() });
                    let r = if paused { r } else { r.on_hover_text("Nothing new starts. The step in hand is finished.") };
                    if r.clicked() {
                        if paused {
                            app.resume_project(p.id);
                        } else {
                            app.pause_project(p.id);
                        }
                    }
                }
            });
        });
        if p.staged() && p.state != State::Reporting {
            soft(ui, &format!("{}.", p.stage_words()));
        }
        ui.add_space(4.0);
        tabs(ui, &mut st.tab, &[(Tab::Overview, "Overview".into()), (Tab::List, format!("Done means {}/{}", p.proven(), p.counted())), (Tab::Work, "Work".into()), (Tab::Chief, chief.clone()), (Tab::Folder, "Folder".into())]);
        match st.tab {
            Tab::Overview => overview(ui, app, st, p),
            Tab::List => {
                body(ui, "Counted from the list you approved. A line turns green only when someone who didn't build it has used it, and Rookery saw it work.");
                ui.add_space(6.0);
                lines(ui, st, p);
            }
            Tab::Work => board(ui, app, st, p),
            Tab::Chief => talk(ui, app, p),
            Tab::Folder => folder_tab(ui, app, st, p),
        }
    });
    foot(ui, &key, |ui| composer(ui, app, st, p));
}

fn more_menu(ui: &mut Ui, app: &mut App, st: &mut Page, p: &Project) {
    action_menu(ui, "More", FOG(), |ui| {
        ui.set_min_width(ts(200.0));
        let item = |ui: &mut Ui, w: &str| {
            let hit = ui.button(rich(w, 14.5, CREAM())).clicked();
            if hit {
                ui.close_menu();
            }
            hit
        };
        if item(ui, "Change the spend limit") {
            st.usd = p.max_usd;
            st.sheet = Sheet::Limit;
        }
        if item(ui, "Show the folder in Finder") {
            show_file(&p.folder, true);
        }
        if p.work_job.is_some() && item(ui, "Stop this step now") {
            app.stop_step_now(p.id);
            app.pause_project(p.id);
        }
        if p.stage_holds() && p.state != State::Finished && item(ui, &format!("Start stage {} anyway", p.stage + 1)) {
            st.sheet = Sheet::Ahead;
        }
        if !matches!(p.state, State::Finished | State::Reporting) && item(ui, "Finish here with a report") {
            st.sheet = Sheet::Wrap;
        }
        if !p.team.is_empty() && item(ui, "Save this team for next time") {
            st.text = format!("{} team", p.name);
            st.sheet = Sheet::SaveTeam;
        }
        if item(ui, "Take it off the street") {
            st.sheet = Sheet::Forget;
        }
    });
}

fn overview(ui: &mut Ui, app: &mut App, st: &mut Page, p: &Project) {
    trouble_card(ui, app, p);
    waiting_cards(ui, app, p);
    pause_card(ui, app, st, p);
    change_card(ui, app, p);
    hire_cards(ui, app, st, p);
    let asks: Vec<Ask> = p.open_asks().cloned().collect();
    for (k, a) in asks.iter().enumerate() {
        ask_card(ui, app, st, p, a, k == 0);
        ui.add_space(10.0);
    }
    let (n, of) = (p.proven(), p.counted());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(strong(&n.to_string(), 34.0, CREAM()));
        ui.label(strong(&format!("of {of} proven"), 18.0, CREAM()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if little(ui, "See each one", "See each line").clicked() {
                st.tab = Tab::List;
            }
        });
    });
    // one part for each line, the proven ones first
    let mut parts: Vec<Shown> = p.items.iter().filter(|i| i.st != St::LeftOut).map(|i| p.shown(i)).collect();
    parts.sort_by_key(|s| match s {
        Shown::Proven => 0,
        Shown::Testing | Shown::Building => 1,
        Shown::Recheck => 2,
        Shown::NotWorking => 3,
        Shown::NeedsYou | Shown::WaitingOnYou => 4,
        _ => 5,
    });
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 14.0), Sense::hover());
    named(ui, &resp, egui::WidgetType::Label, &format!("{n} of {of} proven"), None);
    let w = (r.width() + 4.0) / parts.len().max(1) as f32;
    for (k, s) in parts.iter().enumerate() {
        let q = Rect::from_min_size(egui::pos2(r.left() + w * k as f32, r.top()), Vec2::new(w - 4.0, r.height()));
        let col = match s {
            Shown::NotStarted => BG_LINE(),
            Shown::WaitingOnYou => mix(EMBER(), BG_PANEL(), 0.55),
            Shown::Recheck => mix(LAUREL(), BG_PANEL(), 0.55),
            s => tint(*s),
        };
        ui.painter().rect_filled(q, 4.0, col);
    }
    let count = |l: &[Shown]| parts.iter().filter(|s| l.contains(s)).count();
    let tally: Vec<String> = [
        (count(&[Shown::Building, Shown::Testing]), "in hand"),
        (count(&[Shown::Recheck]), "to test again"),
        (count(&[Shown::NotWorking]), "not working yet"),
        (count(&[Shown::NeedsYou, Shown::WaitingOnYou]), "waiting on you"),
        (count(&[Shown::NotStarted]), "not started"),
    ]
    .iter()
    .filter(|x| x.0 > 0)
    .map(|x| format!("{} {}", x.0, x.1))
    .collect();
    if !tally.is_empty() {
        soft(ui, &tally.join(", "));
    }
    if p.staged() {
        stage_rows(ui, p);
    }
    h2(ui, "The team");
    for a in crate::projects_scene::crew(p) {
        if person_row(ui, app, a, &doing(p, a)) {
            st.sheet = Sheet::Bird(a);
        }
    }
    h2(ui, &format!("Latest from {}", app.name_of(p.chief)));
    match p.latest() {
        Some(l) => {
            soft(ui, &clock(l.at));
            body(ui, &l.text);
        }
        None => body(ui, "Getting everyone started."),
    }
    ui.add_space(6.0);
    if p.not_before > crate::mail::now_secs() {
        soft(ui, &format!("Waiting for a usage limit. It goes on by itself at {}.", clock(p.not_before)));
    }
    soft(ui, &format!("{} spent. What's left is likely to cost {}.", spent_words(app, p), guess_words(app.project_guess(p))));
}

/// Every stage with where it stands: one runs, the later ones wait for it.
fn stage_rows(ui: &mut Ui, p: &Project) {
    h2(ui, "Stages");
    for s in 1..=p.stages.len() as u32 {
        let (word, line) = stage_state(p, s);
        row3(
            ui,
            0.0,
            |ui| mark(ui, word),
            |ui| {
                say(ui, strong(&format!("{s}. {}", p.stage_name(s)), 15.5, if s <= p.stage { CREAM() } else { FOG() }));
                soft(ui, &line);
            },
            |_| {},
        );
        ui.add_space(6.0);
    }
}

fn stage_state(p: &Project, s: u32) -> (Shown, String) {
    let lines: Vec<&Item> = p.stage_lines(s).filter(|i| i.st != St::LeftOut).collect();
    let done = lines.iter().filter(|i| i.st == St::Proven).count();
    let count = format!("{done} of {} proven", lines.len());
    if lines.is_empty() {
        (Shown::LeftOut, "Left out".into())
    } else if done == lines.len() {
        (Shown::Proven, "Proven".into())
    } else if s < p.stage && p.stages[s as usize - 1].without {
        (Shown::NotStarted, format!("You went on without it. {count}"))
    } else if s <= p.stage {
        (Shown::Building, format!("{} {count}", if s < p.stage { "Being tested again." } else if p.state == State::Paused { "Paused here." } else { "Running now." }))
    } else {
        (Shown::NotStarted, format!("{}, when stage {} is proven", plural(lines.len(), "line", "lines"), s - 1))
    }
}

fn person_row(ui: &mut Ui, app: &App, agent: u64, line: &str) -> bool {
    let d = ts(34.0);
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), d + 10.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, 10.0, BG_CARD_HI());
    }
    face_at(ui, app, agent, Rect::from_center_size(egui::pos2(r.left() + 6.0 + d / 2.0, r.center().y), Vec2::splat(d)));
    let name = app.name_of(agent);
    let x = r.left() + 18.0 + d;
    let most = r.width() * 0.4;
    let a = cut(ui, &name, bold(16.0), CREAM(), most);
    let nw = a.size().x.max(ts(80.0)).min(most);
    ui.painter().galley(egui::pos2(x, r.center().y - a.size().y / 2.0), a, CREAM());
    let col = if line.contains("for you") { EMBER() } else { FOG() };
    let b = cut(ui, line, plain(15.0), col, r.right() - 8.0 - x - nw - 12.0);
    ui.painter().galley(egui::pos2(x + nw + 12.0, r.center().y - b.size().y / 2.0), b, col);
    named(ui, &resp, egui::WidgetType::Button, &format!("{name}: {line}"), None);
    resp.on_hover_text(line).clicked()
}

fn lines(ui: &mut Ui, st: &mut Page, p: &Project) {
    let mut stage = 0;
    for i in &p.items {
        if p.staged() && i.stage != stage {
            stage = i.stage;
            h2(ui, &format!("Stage {stage}: {}", p.stage_name(stage)));
            soft(ui, &stage_state(p, stage).1);
        }
        let s = p.shown(i);
        let word = ui.painter().layout_no_wrap(s.words().into(), bold(14.5), tint(s));
        let d = ts(20.0);
        let ink = if s == Shown::LeftOut { FOG() } else { CREAM() };
        let w = (ui.available_width() - d - word.size().x - 40.0).max(80.0);
        let text = if !matches!(s, Shown::Proven | Shown::LeftOut) && p.goes_without_commands(i.n) { format!("{} ({NEEDS_COMMANDS})", i.text) } else { i.text.clone() };
        let g = ui.painter().layout(text, plain(15.5), ink, w);
        let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), g.size().y.max(d) + 20.0), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, 8.0, BG_CARD_HI());
        }
        ui.painter().hline(r.x_range(), r.bottom(), Stroke::new(1.0_f32, BG_LINE()));
        mark_at(ui.painter(), Rect::from_min_size(r.min + Vec2::new(4.0, 10.0), Vec2::splat(d)), s);
        ui.painter().galley(r.min + Vec2::new(d + 16.0, 10.0), g, ink);
        ui.painter().galley(egui::pos2(r.right() - 6.0 - word.size().x, r.top() + 10.0), word, tint(s));
        named(ui, &resp, egui::WidgetType::Button, &format!("{}: {}", s.words(), i.text), None);
        if resp.clicked() {
            st.sheet = Sheet::Line(i.n);
        }
    }
}

fn board(ui: &mut Ui, app: &App, st: &mut Page, p: &Project) {
    let cols: [(&str, &[Shown]); 4] = [
        ("To do", &[Shown::NotStarted, Shown::NeedsYou, Shown::WaitingOnYou]),
        ("Being done", &[Shown::Building, Shown::NotWorking]),
        ("Being tested", &[Shown::Testing, Shown::Recheck]),
        ("Proven", &[Shown::Proven]),
    ];
    let gap = 12.0;
    // two by two where four don't fit
    let per = if ui.available_width() >= ts(145.0) * 4.0 + gap * 3.0 { 4 } else { 2 };
    let w = ((ui.available_width() - gap * (per - 1) as f32) / per as f32).floor();
    for part in cols.chunks(per) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (head, kinds) in part {
                block(ui, w, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    let list: Vec<&Item> = p.items.iter().filter(|i| kinds.contains(&p.shown(i))).collect();
                    say(ui, strong(&format!("{head} {}", list.len()), 15.5, CREAM()));
                    if list.is_empty() {
                        soft(ui, "Nothing here");
                    }
                    for i in list {
                        if board_card(ui, app, p, i, w) {
                            st.sheet = Sheet::Line(i.n);
                        }
                    }
                });
            }
        });
        ui.add_space(14.0);
    }
}

fn board_card(ui: &mut Ui, app: &App, p: &Project, i: &Item, w: f32) -> bool {
    let s = p.shown(i);
    let who = match s {
        Shown::Proven => i.proof.as_ref().map(|f| f.by).unwrap_or(i.tester),
        Shown::Testing | Shown::Recheck if !i.judge => i.tester,
        _ => i.builder,
    };
    let line = match s {
        Shown::Recheck => "Test again".into(),
        Shown::NeedsYou | Shown::WaitingOnYou | Shown::NotWorking => s.words().to_string(),
        Shown::Proven if who == 0 => "You said so".into(),
        _ => app.name_of(who),
    };
    let g = ui.painter().layout(crate::truncate(&i.text, 90), bold(14.5), CREAM(), w - 20.0);
    let d = ts(22.0);
    let gh = g.size().y;
    let hot = s == Shown::NeedsYou;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, gh + d + 28.0), Sense::click());
    let fill = if hot { EMBER_WASH() } else { BG_CARD_HI() };
    ui.painter().rect_filled(r, 10.0, if resp.hovered() { mix(fill, CREAM(), 0.06) } else { fill });
    ui.painter().galley(r.min + Vec2::new(10.0, 10.0), g, CREAM());
    let f = Rect::from_min_size(r.min + Vec2::new(10.0, 18.0 + gh), Vec2::splat(d));
    let col = legible(if hot { EMBER() } else { FOG() });
    let l = cut(ui, &line, plain(14.0), col, w - 28.0 - d);
    if who != 0 {
        face_at(ui, app, who, f);
    } else {
        mark_at(ui.painter(), f, s);
    }
    ui.painter().galley(egui::pos2(f.right() + 8.0, f.center().y - l.size().y / 2.0), l, col);
    named(ui, &resp, egui::WidgetType::Button, &format!("{}: {}. {line}", s.words(), i.text), None);
    resp.clicked()
}

fn talk(ui: &mut Ui, app: &App, p: &Project) {
    if p.talk.is_empty() {
        soft(ui, "Nothing said yet. Ask anything about the project below, or say what should change.");
    }
    for l in &p.talk {
        if l.who == 0 {
            let most = ui.available_width() * 0.82 - 28.0;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                egui::Frame::none().fill(BG_CARD_HI()).rounding(12.0).inner_margin(egui::Margin::symmetric(14.0, 10.0)).show(ui, |ui| {
                    let w = ui.painter().layout(l.text.clone(), plain(15.5), CREAM(), most).size().x.ceil() + 1.0;
                    block(ui, w, |ui| body(ui, &l.text));
                });
            });
        } else {
            row3(
                ui,
                0.0,
                |ui| face_of(ui, app, l.who, ts(32.0)),
                |ui| {
                    ui.horizontal(|ui| {
                        ui.label(strong(&app.name_of(l.who), 15.0, CREAM()));
                        ui.label(rich(&clock(l.at), 14.0, FOG()));
                    });
                    body(ui, &l.text);
                },
                |_| {},
            );
        }
        ui.add_space(12.0);
    }
    if p.chief_job.as_ref().is_some_and(|j| j.kind == JobKind::Talk) {
        soft(ui, &format!("{} is thinking about it\u{2026}", app.name_of(p.chief)));
    }
    // a new line brings the end into view
    let key = egui::Id::new(("project_talk", p.id));
    if ui.ctx().data(|d| d.get_temp::<usize>(key)) != Some(p.talk.len()) {
        ui.ctx().data_mut(|d| d.insert_temp(key, p.talk.len()));
        ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
    }
}

fn composer(ui: &mut Ui, app: &mut App, st: &mut Page, p: &Project) {
    ui.add_space(8.0);
    let name = app.name_of(p.chief);
    let id = egui::Id::new(("project_say", p.id));
    // Enter sends, Shift+Enter starts a new line
    let mut send = ui.memory(|m| m.has_focus(id)) && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
    let mut text = st.say.remove(&p.id).unwrap_or_default();
    let clip = p.state != State::Finished;
    ui.horizontal(|ui| {
        // the buttons first (they grow with the text size), then the field
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let (r, resp) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::click());
            ui.painter().rect_filled(r, 10.0, AMBER());
            crate::icons::draw(ui.painter(), r.shrink(12.0), Icon::Send, on_accent(), 1.2);
            named(ui, &resp, egui::WidgetType::Button, "Send", None);
            send |= resp.clicked();
            if clip && icon_button(ui, Icon::Paperclip, FOG(), 44.0, "Add files").clicked() {
                pick_files(app, st);
            }
            let w = ui.available_width();
            let line = field_line(ui, 15.5);
            grow_field(ui, id, w, line, 5.0, |ui, w| {
                let hint = if clip { format!("Ask {name}, or say what should change") } else { format!("Tell {name} what to add or change") };
                let r = ui.add(egui::TextEdit::multiline(&mut text).id(id).hint_text(hint).desired_rows(1).desired_width(w).frame(false).margin(egui::Margin::symmetric(8.0, 6.0)).font(plain(15.5)));
                name_text(ui, &r, &format!("Message {name}"));
            });
        });
    });
    if send && !text.trim().is_empty() {
        app.project_say(p.id, &text);
        text.clear();
        st.tab = Tab::Chief;
    }
    if !text.is_empty() {
        st.say.insert(p.id, text);
    }
}

fn folder_tab(ui: &mut Ui, app: &mut App, st: &mut Page, p: &Project) {
    if p.state != State::Finished {
        say(ui, strong("From you", 18.0, CREAM()));
        ui.add_space(6.0);
        files_box(ui, app, st, Some(p));
        h2(ui, "Made by the team");
    }
    path_line(ui, &crate::project_files::show(&p.folder));
    ui.add_space(6.0);
    let copies = p.inputs.iter().filter(|i| !i.copy.is_empty()).count();
    let open = p.open_asks().count();
    let desk = p.desk();
    let rows: Vec<(&str, String, PathBuf)> = vec![
        ("from-you", format!("Copies of the {} you added", plural(copies, "thing", "things")), desk.join("from-you")),
        ("plan.md", "The plan you approved, and every change you said yes to".into(), desk.join("plan.md")),
        if p.own_folder { ("Your folder", "What they make, where it belongs".into(), p.folder.clone()) } else { ("work", "What they make".into(), p.folder.join("work")) },
        ("proof", format!("{} of {} tests, each with what was run and what came back", p.proven(), p.counted()), desk.join("proof")),
        ("needs-you.md", if open == 0 { "Nothing open".into() } else { format!("{open} open, with the exact steps") }, desk.join("needs-you.md")),
        ("report.md", if p.report.is_some() { "What was built, what's left for you, and the cost".into() } else { "Written when everything is proven".into() }, desk.join("report.md")),
    ];
    for (name, line, path) in rows {
        let paper = name.ends_with(".md");
        let there = path.exists();
        let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ts(42.0) + 12.0), Sense::click());
        if resp.hovered() && there {
            ui.painter().rect_filled(r, 8.0, BG_CARD_HI());
        }
        let ic = Rect::from_center_size(egui::pos2(r.left() + 16.0, r.center().y), Vec2::splat(ts(20.0)));
        kind_icon(ui.painter(), ic, if paper { InputKind::File } else { InputKind::Folder }, "", FOG());
        two_lines(ui, Rect::from_min_max(egui::pos2(ic.right() + 12.0, r.top()), r.max), name, &line, if there { CREAM() } else { FOG() });
        named(ui, &resp, egui::WidgetType::Button, &format!("{name}. {line}"), None);
        if there && resp.on_hover_text(if paper { "Open it" } else { "Show it in Finder" }).clicked() {
            show_file(&path, !paper);
        }
    }
    ui.add_space(6.0);
    let may: Vec<String> = p.inputs.iter().filter(|i| i.may_change).map(|i| i.name.clone()).collect();
    if p.commands {
        soft(ui, "Agents on this project are told to change nothing outside this folder. While they may run commands without asking, a command could still reach further.");
    } else {
        soft(ui, &if may.is_empty() { "Agents on this project can't change anything outside this folder.".to_string() } else { format!("Agents on this project can't change anything outside this folder, except in {}.", crate::mail::names_list(&may)) });
    }
    if !p.before.is_empty() {
        ui.add_space(6.0);
        soft(ui, "A copy of your folder from before they started is kept.");
        if little(ui, "Show the copy", "Show the copy from before").clicked() {
            show_file(std::path::Path::new(&p.before), true);
        }
    }
    if p.state != State::Finished {
        h2(ui, "Running commands");
        commands_choice(ui, app, p);
    }
}

/// Open a file or show it in Finder. Never from a picture or a test.
fn show_file(p: &std::path::Path, reveal: bool) {
    if !crate::demo_only() && !cfg!(test) {
        crate::roomfiles::open_file(p, reveal);
    }
}

/// Kinds that only show something. Anything else an agent made (a script,
/// an app) is shown in Finder instead of being started.
pub(crate) fn only_shows(p: &str) -> bool {
    let e = p.rsplit('/').next().unwrap_or("").rsplit_once('.').map(|x| x.1.to_lowercase()).unwrap_or_default();
    ["html", "htm", "pdf", "png", "jpg", "jpeg", "gif", "webp", "svg", "txt", "md", "csv", "xlsx", "docx", "pptx", "mp3", "wav", "m4a", "mp4", "mov"].contains(&e.as_str())
}

/// "Try it now": a page opens in the browser, a file in its own app.
fn try_it(ui: &mut Ui, p: &Project, word: &str) {
    let what = crate::project_run::opens(&p.folder, &p.try_it);
    let r = button(ui, if what.is_some() { word } else { "Show the files" }, true);
    let r = match &what {
        Some(w) => r.on_hover_text(w),
        None => r,
    };
    if !r.clicked() {
        return;
    }
    match what {
        Some(w) if w.starts_with("http") => {
            if !crate::demo_only() && !cfg!(test) {
                ui.ctx().open_url(egui::OpenUrl::new_tab(w));
            }
        }
        Some(w) => show_file(&p.folder.join(&w), !only_shows(&w)),
        None => show_file(&p.folder, true),
    }
}

// ------------------------------------------------------------ what needs the person

/// An agent's browser waits for the person, or did and gave up. The same
/// request is in the agent's own chat, and either place answers it.
fn waiting_cards(ui: &mut Ui, app: &mut App, p: &Project) {
    use crate::browsing::{AskKind as Stop, Choice};
    let line = |n: Option<u32>| n.and_then(|n| p.item(n)).map(|i| format!(" It's for \u{201c}{}\u{201d}.", crate::truncate(i.text.trim_end_matches('.'), 90))).unwrap_or_default();
    for w in &p.waiting {
        let name = app.name_of(w.agent);
        if !matches!(w.kind, Stop::SignIn | Stop::Human) {
            // the rarer ones show in full, as they do in the chat
            let m = app.agent_by_id(w.agent).and_then(|a| a.messages.iter().find(|m| m.id == w.card)).cloned();
            if let Some(m) = m {
                crate::shell::browser_ask_card(ui, app, w.agent, &m);
                ui.add_space(6.0);
            }
            continue;
        }
        let sign = w.kind == Stop::SignIn;
        let left = ((w.until - crate::mail::now_secs()).max(0) + 59) / 60;
        needs_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            say(ui, strong(&if sign { format!("{name} needs you to sign in to {}", w.site) } else { format!("{} asks {name} to show it's human", w.site) }, 18.0, CREAM()));
            body(ui, &format!("{}{} It waits {} more, then goes on without.", if sign { format!("Sign in yourself, in {name}'s own browser window. Rookery doesn't see what you type.") } else { "Agents never do that themselves. Deal with it in its browser window, then hand it back.".to_string() }, line(w.line), plural(left as usize, "minute", "minutes")));
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                if button(ui, "Show its browser", true).clicked() && !crate::demo_only() && !cfg!(test) {
                    app.show_browser_window(w.agent);
                }
                if button(ui, if sign { "I've signed in" } else { "Done, hand it back" }, false).clicked() {
                    app.answer_browser_ask(w.agent, w.card, Choice::SignedIn);
                }
                if button(ui, "Go on without", false).clicked() {
                    app.answer_browser_ask(w.agent, w.card, if sign { Choice::Skip } else { Choice::Decline });
                }
            });
        });
        ui.add_space(10.0);
    }
    for t in p.missed().cloned().collect::<Vec<_>>() {
        let name = app.name_of(t.agent);
        let crate::project_try::Need::Page { url, .. } = &t.need else { continue };
        let site = crate::engines::browser::host_of(url).unwrap_or_default();
        needs_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            say(ui, strong(&format!("{name} isn't signed in to {site}"), 18.0, CREAM()));
            body(ui, &format!("{}{} You can still do it, in {name}'s own browser.", t.why, line(t.items.first().copied())));
            ui.add_space(8.0);
            try_buttons(ui, app, p, &t, &name);
            if app.signing_in(t.id).is_none() {
                ui.add_space(6.0);
                if little(ui, "Go on without", &format!("Go on without {site}")).clicked() {
                    app.without_sign_in(p.id, t.id);
                }
            }
        });
        ui.add_space(10.0);
    }
}

/// Team members who are no longer there.
fn gone(app: &App, p: &Project) -> Vec<u64> {
    p.team.iter().map(|m| m.agent).filter(|x| app.agent_by_id(*x).is_none_or(|a| a.archived)).collect()
}

fn pause_card(ui: &mut Ui, app: &mut App, st: &mut Page, p: &Project) {
    let (spent, _) = app.project_spent(p);
    let left = app.project_guess(p);
    let (title, text) = match &p.pause {
        Some(Pause::Money { next }) => (
            format!("${spent:.2} of {} is spent", usd(p.max_usd)),
            format!("The next step is likely to cost about ${next:.2}, which could pass your limit, so nothing new has started. {} of {} are proven, and nothing is lost. The rest is likely to cost {}.", p.proven(), p.counted(), guess_words(left)),
        ),
        Some(Pause::Tokens) => ("The token limit is reached".into(), "Some of these agents have no known price, so their work is counted in tokens, and they've used what this project allowed. Nothing is lost.".into()),
        Some(Pause::Engine { agent, why }) => (format!("{} can't run right now", app.name_of(*agent)), why.clone()),
        Some(Pause::Team { why }) => ("Someone is missing".into(), why.clone()),
        _ => return,
    };
    needs_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        say(ui, strong(&title, 18.0, CREAM()));
        body(ui, &text);
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            match p.pause.clone() {
                Some(Pause::Money { next }) => {
                    let to = (spent + (left.0.max(next) * 1.25).max(1.0)).ceil().max(p.max_usd + 1.0);
                    if button(ui, &format!("Go on, up to {}", usd(to)), true).clicked() {
                        app.project_limit(p.id, to);
                    }
                    if button(ui, "Another amount", false).clicked() {
                        st.usd = to;
                        st.sheet = Sheet::Limit;
                    }
                    if button(ui, "Finish here", false).clicked() {
                        st.sheet = Sheet::Wrap;
                    }
                }
                Some(Pause::Tokens) => {
                    if button(ui, "Allow as many again", true).clicked() {
                        app.project_more_tokens(p.id);
                    }
                    if button(ui, "Finish here", false).clicked() {
                        st.sheet = Sheet::Wrap;
                    }
                }
                Some(Pause::Engine { .. }) => {
                    if button(ui, "Try again", true).clicked() {
                        app.resume_project(p.id);
                    }
                    if button(ui, "Open Settings", false).clicked() {
                        app.tab = Tab_::Settings;
                    }
                }
                _ => {
                    // someone who can take over what the missing one did
                    let out = gone(app, p);
                    let test = p.team.iter().filter(|m| out.contains(&m.agent)).all(|m| m.tests && !m.builds) && !out.is_empty();
                    let mut new = None;
                    if let Some(a) = suggest(app, p, test) {
                        if button(ui, &format!("Add {}", app.name_of(a)), true).clicked() {
                            new = Some(Some(Member { agent: a, job: part_words(test).into(), builds: !test, tests: test, mine: true }));
                        }
                    }
                    if button(ui, "Go on with who's there", false).clicked() {
                        new = Some(None);
                    }
                    if let (Some(m), Some(q)) = (new, app.projects.get_mut(p.id)) {
                        q.team.retain(|x| !out.contains(&x.agent));
                        q.team.extend(m);
                        app.resume_project(p.id);
                    }
                }
            }
        });
    });
    ui.add_space(10.0);
}

/// A change of plan: what's new, what it undoes, what it costs, yes or no.
fn change_card(ui: &mut Ui, app: &mut App, p: &Project) {
    let Some(c) = &p.change else { return };
    let cost = app.change_cost(p, c);
    let lost = p.loses(c);
    needs_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        say(ui, strong("Change the plan?", 18.0, CREAM()));
        if !c.why.is_empty() {
            body(ui, &c.why);
        }
        ui.add_space(4.0);
        let line = |ui: &mut Ui, head: &str, text: &str| {
            say(ui, strong(head, 14.5, legible(FOG())));
            body(ui, text);
            ui.add_space(4.0);
        };
        let was = |n: u32| p.item(n).map(|i| i.text.clone()).unwrap_or_default();
        for i in &c.add {
            line(ui, &if i.stage > 0 && p.stages.len() + c.stages.len() > 1 { format!("New, in stage {}", i.stage) } else { "New".into() }, &i.text);
        }
        for (n, text, _) in &c.edit {
            line(ui, "Changed", &if was(*n) == *text { format!("{text} (only how it's tested changes)") } else { format!("{text}\nIt was: {}", was(*n)) });
        }
        for n in &c.remove {
            line(ui, "Left out", &was(*n));
        }
        for m in &c.team {
            line(ui, "Joins the team", &format!("{}: {}", app.name_of(m.agent), m.job));
        }
        for h in &c.hires {
            line(ui, "Missing", &format!("Nobody here can {}. After you say yes, you decide whether Rookery makes a new agent for it.", h.skill));
        }
        if let Some(l) = c.limit {
            line(ui, "New limit", &format!("{} instead of {}", usd(l), usd(p.max_usd)));
        }
        let over = app.project_spent(p).0 + app.project_guess(p).0 + cost.0 > c.limit.unwrap_or(p.max_usd);
        let mut sum = if cost.0 < 0.005 && cost.1 == 0 { "It should cost nothing more.".to_string() } else { format!("It's likely to cost {} more, {}.", guess_words(cost), if over { "which may pass your limit" } else { "still under your limit" }) };
        sum.push_str(&match lost.len() {
            0 => " Nothing that's proven is undone.".to_string(),
            1 => " One proven line has to be tested again:".into(),
            k => format!(" {k} proven lines have to be tested again:"),
        });
        body(ui, &sum);
        for n in lost.iter().take(6) {
            row3(ui, 0.0, |ui| mark(ui, Shown::Recheck), |ui| say(ui, rich(&was(*n), 15.0, CREAM())), |_| {});
        }
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if button(ui, "Yes, change it", true).clicked() {
                app.answer_change(p.id, true);
            }
            if button(ui, "No, keep the plan", false).clicked() {
                app.answer_change(p.id, false);
            }
        });
    });
    ui.add_space(10.0);
}

/// "Fennel", or words for a draft that has no name yet.
fn called(h: &Hire) -> &str {
    if h.name.is_empty() {
        "it"
    } else {
        &h.name
    }
}

/// What someone would still do here once the drafts have joined, and what it
/// does now: "Builds 3 lines and tests 2.", "Fennel takes its 2 lines."
fn lines_words((b, t): (usize, usize), now: (usize, usize), taken: &str) -> String {
    let of = |n: usize| plural(n, "line", "lines");
    match (b, t) {
        (0, 0) if now != (0, 0) => format!("{taken} its {}.", of(now.0 + now.1)),
        (0, 0) => "Has nothing to do here.".into(),
        (b, 0) => format!("Builds {}.", of(b)),
        (0, t) => format!("Tests {}.", of(t)),
        (b, t) => format!("Builds {} and tests {t}.", of(b)),
    }
}

/// Every agent the chief wants, first all at once and then one by one.
pub(crate) fn hire_cards(ui: &mut Ui, app: &mut App, st: &mut Page, p: &Project) {
    if p.hires.len() > 1 {
        hires_card(ui, app, p);
    }
    for h in &p.hires {
        hire_card(ui, app, st, p, h);
    }
}

/// Two or more drafts: who they are, who'd step aside, and one yes for it all.
fn hires_card(ui: &mut Ui, app: &mut App, p: &Project) {
    let chief = app.name_of(p.chief);
    let n = p.hires.len();
    let all = if n == 2 { "both".to_string() } else { format!("all {n}") };
    let named = p.hires.iter().all(|h| !h.name.is_empty());
    let out = p.who_leaves(&p.hires);
    let mut yes = false;
    needs_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        say(ui, strong(&format!("{chief} wants {n} new agents for this project"), 18.0, CREAM()));
        // what to decide and its button first, so they show without scrolling
        match &out {
            _ if !named => body(ui, "You decide. Give each one a name below, and create them one by one."),
            None => body(ui, &format!("You decide. They don't all fit: a team is {TEAM_MAX} at most, {chief} included, and somebody has to be left to build and to test. Choose one by one below.")),
            Some(out) => {
                let mut words = format!("You decide. Rookery makes them and adds them to this project when you press Create {all}.");
                if !out.is_empty() {
                    let left: Vec<String> = out.iter().map(|a| app.name_of(*a)).collect();
                    words.push_str(&format!(" A team is {TEAM_MAX} at most, so {} would step aside. {} in Rookery.", crate::mail::names_list(&left), if left.len() == 1 { "It stays" } else { "They stay" }));
                }
                body(ui, &words);
                ui.add_space(6.0);
                yes = button(ui, &format!("Create {all}{}", if out.is_empty() { "" } else { " and swap" }), true).clicked();
            }
        }
        ui.add_space(8.0);
        for h in &p.hires {
            body(ui, &format!("{}: {}", if h.name.is_empty() { "No name yet" } else { &h.name }, crate::truncate(&h.job, 120)));
        }
        if let Some(out) = out.as_ref().filter(|o| named && !o.is_empty()) {
            ui.add_space(6.0);
            say(ui, strong("Who would step aside", 15.5, CREAM()));
            for (m, lines, _) in p.leavers(&p.hires).iter().filter(|l| out.contains(&l.0.agent)) {
                body(ui, &format!("{}: {}{}", app.name_of(m.agent), lines_words(*lines, p.lines_of(m.agent), "The new agents take"), if m.mine { " You picked it yourself." } else { "" }));
            }
            soft_dark(ui, "To pick who yourself, create them one by one below.");
        }
    });
    ui.add_space(10.0);
    if let (true, Some(out)) = (yes, out) {
        let make: Vec<_> = p.hires.iter().map(|h| (h.id, h.name.clone(), h.job.clone(), h.told.clone())).collect();
        create(app, p, &make, &out);
    }
}

/// Small words on a needs-you card, dark enough to read there.
fn soft_dark(ui: &mut Ui, s: &str) {
    say(ui, rich(s, 14.5, legible(FOG())));
}

/// Make these drafts and let `out` step aside. Returns true when it's done.
fn create(app: &mut App, p: &Project, make: &[(u64, String, String, String)], out: &[u64]) -> bool {
    let before = app.agents.len();
    let left: Vec<String> = out.iter().map(|a| app.name_of(*a)).collect();
    if let Err(e) = app.create_hires(p.id, make, out) {
        app.say(e);
        return false;
    }
    // the names they got: one may have been taken
    let new: Vec<String> = app.agents[before..].iter().map(|a| a.name.clone()).collect();
    if !new.is_empty() {
        let mut said = format!("{} {} on the team.", crate::mail::names_list(&new), if new.len() == 1 { "is" } else { "are" });
        if !left.is_empty() {
            said.push_str(&format!(" {} stepped aside and {} still in Rookery.", crate::mail::names_list(&left), if left.len() == 1 { "is" } else { "are" }));
        }
        app.say(said);
    }
    true
}

/// A skill nobody here has: who is drafted for it, and the four ways on.
fn hire_card(ui: &mut Ui, app: &mut App, st: &mut Page, p: &Project, h: &Hire) {
    let chief = app.name_of(p.chief);
    let who = called(h);
    let lines: Vec<&Item> = h.items.iter().filter_map(|n| p.item(*n)).collect();
    let full = p.over_by(1) > 0;
    needs_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        say(ui, strong(&if h.name.is_empty() { format!("{chief} wants a new agent") } else { format!("{chief} wants a new agent: {}", h.name) }, 18.0, CREAM()));
        body(ui, &crate::truncate(&h.job, 120));
        body(ui, &format!("Nobody here can {}.", h.skill));
        ui.add_space(8.0);
        // without a name, the person gives it one first
        let word = if h.name.is_empty() { "Name it and create".to_string() } else { format!("Create {}", h.name) };
        body(ui, &format!("You decide. Rookery makes {who} and adds it to this project when you press Create.{}", if full { " The team is full, so you'll pick who steps aside." } else { "" }));
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            let draft = (h.name.clone(), h.job.clone(), h.told.clone());
            if button(ui, &word, true).clicked() {
                if !full && !h.name.is_empty() {
                    create(app, p, &[(h.id, draft.0.clone(), draft.1.clone(), draft.2.clone())], &[]);
                } else {
                    st.sheet = if h.name.is_empty() { Sheet::Hire(h.id) } else { Sheet::Aside(h.id) };
                    st.hire = draft.clone();
                }
            }
            if !h.name.is_empty() && button(ui, "Edit first", false).clicked() {
                st.hire = draft;
                st.sheet = Sheet::Hire(h.id);
            }
            if button(ui, "Use someone I have", false).clicked() {
                st.sheet = Sheet::Cover(h.id);
            }
            if button(ui, "Go without", false).clicked() {
                fill(app, p, h, Fill::Without);
            }
        });
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
            let mut fold = |ui: &mut Ui, told: bool, shut: &str, open: &str, name: &str| {
                let word = if st.unfolded.contains(&(h.id, told)) { open } else { shut };
                if little(ui, word, &format!("{word}{name}")).clicked() && !st.unfolded.remove(&(h.id, told)) {
                    st.unfolded.insert((h.id, told));
                }
            };
            if !lines.is_empty() {
                let words = format!("Needed for {} of the {}", lines.len(), plural(p.counted(), "line", "lines"));
                // as tall as the buttons beside it, so they share a middle
                let size = ui.painter().layout_no_wrap(words.clone(), plain(15.5), CREAM()).size();
                ui.add_sized(size + Vec2::new(4.0, 16.0), egui::Label::new(rich(&words, 15.5, CREAM())));
                fold(ui, false, "Show", "Hide", &format!(" the lines that need {who}"));
            }
            fold(ui, true, "Read its instructions", "Hide its instructions", &if h.name.is_empty() { String::new() } else { format!(": {}", h.name) });
        });
        if st.unfolded.contains(&(h.id, false)) {
            ui.add_space(4.0);
            for x in &lines {
                body(ui, &format!("{}. {}", x.n, x.text));
            }
        }
        if st.unfolded.contains(&(h.id, true)) {
            ui.add_space(4.0);
            // the job is above already, unless it was too long to show whole
            let job = if h.job.chars().count() > 120 { h.job.as_str() } else { "" };
            for s in [h.why.as_str(), job, h.told.as_str()] {
                if !s.is_empty() {
                    body(ui, s);
                    ui.add_space(4.0);
                }
            }
            soft_dark(ui, &format!("It runs on {}, works in this project's folder, and asks before any change outside projects. It stays in Rookery afterwards.", crate::creator::new_engine(app)));
        }
    });
    ui.add_space(10.0);
}

/// The team is full: who makes room for the draft in `st.hire`.
fn aside_sheet(ui: &mut Ui, app: &mut App, st: &mut Page, p: &Project, h: &Hire) -> bool {
    let name = st.hire.0.trim().to_string();
    let chief = app.name_of(p.chief);
    title(ui, &format!("Who steps aside for {name}?"));
    body(ui, &format!("A team is {TEAM_MAX} at most, {chief} included. Pick one, and Rookery makes {name} and swaps them. Whoever steps aside stays in Rookery with all its chats, and someone else takes its lines."));
    ui.add_space(8.0);
    let (can, cant): (Vec<_>, Vec<_>) = p.leavers(std::slice::from_ref(h)).into_iter().partition(|l| l.2);
    let mut got = None;
    for (k, (m, lines, _)) in can.iter().enumerate() {
        if k < 2 {
            say(ui, strong(if k == 0 { "Suggested" } else { "Or someone else" }, 14.5, legible(FOG())));
        }
        let words = lines_words(*lines, p.lines_of(m.agent), &format!("{name} takes"));
        if person_row(ui, app, m.agent, &format!("{}{words} {}", if m.mine { "Your pick. " } else { "" }, m.job)) {
            got = Some(m.agent);
        }
    }
    if can.is_empty() {
        body(ui, &format!("Nobody can step aside right now. You can still use someone you have instead of {name}, or go without."));
    }
    for (m, ..) in &cant {
        let busy = p.work_job.as_ref().is_some_and(|j| j.agent == m.agent);
        let tests = m.tests && !m.builds;
        ui.add_space(4.0);
        soft(ui, &format!("{} can't step aside{}.", app.name_of(m.agent), if busy { " now: it's in the middle of a step" } else if tests { ": nobody would be left to test" } else { ": nobody would be left to do its part" }));
    }
    got.is_some_and(|a| {
        let (name, job, told) = st.hire.clone();
        create(app, p, &[(h.id, name, job, told)], &[a])
    })
}

/// Returns true when it's settled.
fn fill(app: &mut App, p: &Project, h: &Hire, what: Fill) -> bool {
    match app.answer_hire(p.id, h.id, what) {
        Ok(()) => true,
        Err(e) => {
            app.say(e);
            false
        }
    }
}

fn hire_sheet(ui: &mut Ui, app: &mut App, st: &mut Page, p: &Project, h: &Hire) -> bool {
    title(ui, "Before it joins");
    say(ui, strong("Name", 14.5, legible(FOG())));
    let w = ui.available_width() - 24.0;
    let r = field(ui, &mut st.hire.0, "A short name", "Name of the new agent", w);
    first_box(ui, &r);
    ui.add_space(8.0);
    say(ui, strong("What it does", 14.5, legible(FOG())));
    area(ui, &mut st.hire.1, 2, "", "What it does");
    ui.add_space(8.0);
    say(ui, strong("What it's told", 14.5, legible(FOG())));
    area(ui, &mut st.hire.2, 4, "How it should work, and what it must never do", "What it's told");
    ui.add_space(4.0);
    soft(ui, "It's also told to ask before deleting anything and to say when it's unsure. You can change everything about it later on Home.");
    ui.add_space(10.0);
    let ok = !st.hire.0.trim().is_empty() && !st.hire.1.trim().is_empty();
    let full = p.over_by(1) > 0;
    let word = if full { "Pick who steps aside".to_string() } else if ok { format!("Create {}", crate::truncate(st.hire.0.trim(), 24)) } else { "Create".into() };
    if !go(ui, &word, ok) {
        return false;
    }
    if full {
        st.sheet = Sheet::Aside(h.id);
        return false;
    }
    let (name, job, told) = st.hire.clone();
    create(app, p, &[(h.id, name, job, told)], &[])
}

fn cover_sheet(ui: &mut Ui, app: &mut App, p: &Project, h: &Hire) -> bool {
    title(ui, &format!("Who should {}?", h.skill));
    let full = p.team.len() + 1 >= TEAM_MAX;
    let list: Vec<(u64, String)> = app.agents.iter().filter(|a| !a.archived && a.provider.is_real() && a.id != p.chief && (!full || p.member(a.id).is_some())).map(|a| (a.id, a.role.clone())).collect();
    if list.is_empty() {
        soft(ui, "There's nobody else yet.");
    }
    if full {
        soft(ui, "The team is full, so these are the ones already on it.");
    }
    let mut got = None;
    for (a, role) in list {
        let line = if p.member(a).is_some() { format!("On the team. {role}") } else { role };
        if person_row(ui, app, a, &line) {
            got = Some(a);
        }
    }
    got.is_some_and(|a| fill(app, p, h, Fill::Use(a)))
}

fn steps(ui: &mut Ui, list: &[String]) {
    for (k, s) in list.iter().enumerate() {
        row3(
            ui,
            0.0,
            |ui| {
                ui.label(strong(&format!("{}.", k + 1), 15.5, CREAM()));
            },
            |ui| body(ui, s),
            |_| {},
        );
    }
}

fn code(ui: &mut Ui, s: &str, color: Color32) {
    ui.add(egui::Label::new(RichText::new(s).font(mono(14.0)).color(color)).wrap());
}
fn code_frame() -> egui::Frame {
    egui::Frame::none().fill(BG_DEEP()).rounding(8.0).inner_margin(egui::Margin::symmetric(12.0, 10.0))
}

fn ask_card(ui: &mut Ui, app: &mut App, st: &mut Page, p: &Project, a: &Ask, first: bool) {
    let open = first != st.folded.contains(&a.id);
    let mut answer: Option<Reply> = None;
    let mut attach = false;
    needs_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        if !open {
            let bw = strong_width(ui, "Show", 15.0) + 28.0;
            row3(
                ui,
                bw,
                |_| {},
                |ui| say(ui, strong(&a.title, 17.0, CREAM())),
                |ui| {
                    if little(ui, "Show", &format!("Show: {}", a.title)).clicked() {
                        flip(&mut st.folded, a.id);
                    }
                },
            );
            return;
        }
        say(ui, strong(&a.title, 18.0, CREAM()));
        let mut why = a.why.trim().to_string();
        let waits = p.behind(&a.items);
        if a.beside {
            why.push_str(" The work goes on meanwhile.");
        } else if a.kind == AskKind::Do && !a.items.is_empty() && waits > 0 {
            why.push_str(&format!(" It's holding up {waits} of the {}.", p.counted()));
        }
        if !why.is_empty() {
            body(ui, why.trim());
        }
        if let AskKind::Allow { detail, action, .. } = &a.kind {
            ui.add_space(6.0);
            code_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                code(ui, if detail.is_empty() { action } else { detail }, CREAM());
            });
        }
        if !a.steps.is_empty() {
            ui.add_space(6.0);
            say(ui, strong(&if a.minutes > 0 { format!("The exact steps, about {}", plural(a.minutes as usize, "minute", "minutes")) } else { "The exact steps".into() }, 15.5, CREAM()));
            steps(ui, &a.steps);
        }
        ui.add_space(8.0);
        let look = matches!(a.wish, Wish::Look(_)) && a.kind == AskKind::Do;
        if let Wish::Look(tell) = &a.wish {
            say(ui, strong(&if tell.is_empty() { "Tell them what you saw".to_string() } else { format!("Tell them: {tell}") }, 15.5, CREAM()));
            ui.add_space(4.0);
        }
        let hint = match a.kind {
            AskKind::Do if look => "What you saw, in your own words",
            AskKind::Do if a.wish == Wish::Give => "Paste it here, or say where it is",
            AskKind::Do => "Paste a key or add a note, if there is one",
            AskKind::Decide => "Your answer",
            AskKind::Judge => "What should be different?",
            AskKind::Stuck => "A hint, if you have one",
            AskKind::Allow { .. } | AskKind::Stage(_) => "",
            AskKind::NoCommands => "How it could be done without, if you know",
            AskKind::Look | AskKind::CheckIn => "Anything to change?",
        };
        if !hint.is_empty() {
            area(ui, st.words.entry(a.id).or_default(), 1, hint, &format!("{}: {hint}", a.title));
            if a.kind == AskKind::Do && !look {
                say(ui, rich("A key goes in a file in the project's folder that only the code reads. It's kept out of the messages.", 14.5, legible(FOG())));
            }
            ui.add_space(8.0);
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            let mut press = |ui: &mut Ui, word: &str, main: bool, r: Reply| {
                if button(ui, word, main).clicked() {
                    answer = Some(r);
                }
            };
            match &a.kind {
                AskKind::Do => {
                    press(ui, if look { "Tell them" } else { "I've done this" }, true, Reply::Done);
                    if button(ui, "Add a file", false).on_hover_text("A picture or any other file. It's copied into the project's folder.").clicked() {
                        attach = true;
                    }
                    if button(ui, "I couldn't", false).on_hover_text("Say why if you like. They find another way, and don't ask for this again.").clicked() {
                        answer = Some(Reply::Couldnt);
                    }
                }
                AskKind::Decide => press(ui, "Answer", true, Reply::Done),
                AskKind::Stage(n) => press(ui, &format!("Start stage {}", n + 1), true, Reply::Yes),
                AskKind::NoCommands => {
                    press(ui, "Allow commands", true, Reply::AllowAll);
                    press(ui, "Try without, with my hint", false, Reply::TryAgain);
                    press(ui, if a.items.len() == 1 { "Leave it out" } else { "Leave them out" }, false, Reply::LeaveOut);
                }
                AskKind::CheckIn => press(ui, "Carry on", true, Reply::Done),
                AskKind::Look => {
                    try_it(ui, p, "Try it now");
                    press(ui, "Carry on", false, Reply::Done);
                }
                AskKind::Judge => {
                    try_it(ui, p, "Look at it");
                    press(ui, "It's right", false, Reply::Yes);
                    press(ui, "Not yet", false, Reply::No);
                }
                AskKind::Allow { .. } => {
                    press(ui, "Allow once", true, Reply::AllowOnce);
                    press(ui, "Allow commands in this project", false, Reply::AllowAll);
                    press(ui, "Don't allow", false, Reply::No);
                }
                AskKind::Stuck => {
                    press(ui, "Try again", true, Reply::TryAgain);
                    let (b, t) = a.items.first().and_then(|n| p.item(*n)).map(|i| (i.builder, i.tester)).unwrap_or((0, 0));
                    for m in p.team.iter().filter(|m| m.agent != b && m.agent != t && app.agent_by_id(m.agent).is_some_and(|a| !a.archived)).take(2) {
                        press(ui, &format!("Give it to {}", app.name_of(m.agent)), false, Reply::GiveTo(m.agent));
                    }
                    press(ui, "Leave it out", false, Reply::LeaveOut);
                }
            }
            if matches!(a.kind, AskKind::Do | AskKind::Decide | AskKind::Stuck | AskKind::Stage(_) | AskKind::NoCommands) && button(ui, &format!("Ask {}", app.name_of(p.chief)), false).clicked() {
                st.say.insert(p.id, format!("About \u{201c}{}\u{201d}: ", a.title));
                st.tab = Tab::Chief;
                ui.memory_mut(|m| m.request_focus(egui::Id::new(("project_say", p.id))));
            }
        });
        if matches!(a.kind, AskKind::Allow { .. }) {
            ui.add_space(4.0);
            say(ui, rich("\u{201c}Allow commands in this project\u{201d} lets the whole team run anything from now on without asking. You can switch it off under Folder.", 14.5, legible(FOG())));
        }
    });
    if attach && !crate::demo_only() && !cfg!(test) {
        for f in rfd::FileDialog::new().set_title("Add to your answer").pick_files().unwrap_or_default() {
            attach_to(app, st, p.id, a.id, &f);
        }
    }
    if let Some(r) = answer {
        let words = st.words.get(&a.id).cloned().unwrap_or_default();
        match app.answer_ask(p.id, a.id, r, &words) {
            Ok(()) => {
                st.words.remove(&a.id);
                st.folded.remove(&a.id);
            }
            Err(e) => app.say(e),
        }
    }
}

/// Copy a file in and name it in the answer being written.
pub(crate) fn attach_to(app: &mut App, st: &mut Page, id: u64, ask: u64, f: &std::path::Path) {
    let Some(p) = app.projects.get_mut(id) else { return };
    match p.attach(f) {
        Ok(rel) => {
            let w = st.words.entry(ask).or_default();
            if !w.trim().is_empty() {
                w.push(' ');
            }
            w.push_str(&format!("(See {rel})"));
        }
        Err(e) => app.note_for_you(e),
    }
}

fn flip(set: &mut HashSet<u64>, id: u64) {
    if !set.remove(&id) {
        set.insert(id);
    }
}

// ------------------------------------------------------------ finished

pub(crate) fn finished(ui: &mut Ui, app: &mut App, st: &mut Page, p: &Project) {
    let chief = app.name_of(p.chief);
    if st.tab == Tab::Work {
        st.tab = Tab::Overview;
    }
    let key = format!("end{}", st.tab as u8);
    scrolled(ui, &key, |ui| {
        ui.horizontal(|ui| {
            back(ui, st);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| more_menu(ui, app, st, p));
        });
        who_head(ui, app, p.chief, &format!("{} is finished", p.name), &format!("{}. {} spent.", p.score(), spent_words(app, p)));
        tabs(ui, &mut st.tab, &[(Tab::Overview, "Report".into()), (Tab::List, "Proof".into()), (Tab::Folder, "Folder".into()), (Tab::Chief, chief.clone())]);
        trouble_card(ui, app, p);
        change_card(ui, app, p);
        match st.tab {
            Tab::List => {
                body(ui, "Open any line to see how it was tested.");
                ui.add_space(6.0);
                lines(ui, st, p);
            }
            Tab::Folder => folder_tab(ui, app, st, p),
            Tab::Chief => talk(ui, app, p),
            _ => report(ui, app, p),
        }
    });
    foot(ui, &key, |ui| composer(ui, app, st, p));
}

fn report(ui: &mut Ui, app: &App, p: &Project) {
    let chief = app.name_of(p.chief);
    let Some(r) = &p.report else { return };
    if !r.left.is_empty() {
        needs_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            say(ui, strong(&if r.left.len() == 1 { "One thing left for you".to_string() } else { format!("{} things left for you", r.left.len()) }, 18.0, CREAM()));
            for y in &r.left {
                ui.add_space(4.0);
                say(ui, strong(&y.title, 15.5, CREAM()));
                if !y.why.is_empty() {
                    body(ui, &y.why);
                }
                steps(ui, &y.steps);
            }
        });
        ui.add_space(10.0);
    }
    ui.horizontal(|ui| try_it(ui, p, "Open it"));
    if !p.try_steps.is_empty() {
        ui.add_space(4.0);
        soft(ui, "To start it first:");
        for s in &p.try_steps {
            code(ui, s, CREAM());
        }
    }
    h2(ui, "What you have now");
    body(ui, &r.have);
    let out: Vec<&Item> = p.items.iter().filter(|i| i.st == St::LeftOut).collect();
    if !out.is_empty() {
        h2(ui, "What was left out");
        for i in out {
            row3(ui, 0.0, |ui| mark(ui, Shown::LeftOut), |ui| body(ui, &i.text), |_| {});
        }
    }
    h2(ui, "What nobody has tested");
    if r.untested.is_empty() {
        body(ui, &format!("{chief} knows of nothing. Anything that isn't on the list wasn't tested."));
    } else {
        for u in &r.untested {
            body(ui, u);
        }
        soft(ui, &format!("It wasn't on the list, so {chief} isn't claiming it works."));
    }
    h2(ui, "What it cost");
    let mut used = p.used.clone();
    used.sort_by(|a, b| b.usd.total_cmp(&a.usd).then(b.tokens.cmp(&a.tokens)));
    let share = |u: &Used| if u.usd > 0.0 { u.usd } else { u.tokens as f64 * 1e-6 };
    let most = used.iter().map(share).fold(1e-9, f64::max);
    for u in &used {
        let d = ts(28.0);
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), d + 8.0), Sense::hover());
        face_at(ui, app, u.agent, Rect::from_center_size(egui::pos2(r.left() + d / 2.0, r.center().y), Vec2::splat(d)));
        let nx = r.left() + d + 12.0;
        let nw = (r.width() * 0.26).min(ts(130.0));
        let g = cut(ui, &app.name_of(u.agent), bold(15.5), CREAM(), nw);
        ui.painter().galley(egui::pos2(nx, r.center().y - g.size().y / 2.0), g, CREAM());
        let m = ui.painter().layout_no_wrap(crate::project_files::used_words(u), plain(15.0), FOG());
        let mx = r.right() - m.size().x;
        ui.painter().galley(egui::pos2(mx, r.center().y - m.size().y / 2.0), m, FOG());
        // one end for every bar, whatever the money's width
        let x0 = nx + nw + 10.0;
        let w = (r.right() - ts(90.0) - x0).min(mx - 10.0 - x0).max(0.0);
        ui.painter().rect_filled(Rect::from_min_size(egui::pos2(x0, r.center().y - 5.0), Vec2::new((w * (share(u) / most) as f32).max(2.0), 10.0)), 4.0, AMBER());
    }
    if !p.learned.is_empty() {
        h2(ui, "What this team learned");
        for l in p.learned.iter().take(6) {
            body(ui, l);
        }
    }
    ui.add_space(8.0);
    soft(ui, &format!("To change or add something, tell {chief} below. The same team comes back, and knows what it learned here."));
}

// ------------------------------------------------------------ sheets

pub(crate) fn sheet(ctx: &egui::Context, app: &mut App, st: &mut Page) {
    if st.sheet == Sheet::None {
        return;
    }
    let p = if let View::One(id) = st.view { app.projects.get(id).cloned() } else { None };
    let mut shut = false;
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("project_dim")).sense(BLOCK).order(egui::Order::Middle).fixed_pos(egui::Pos2::ZERO).show(ctx, |ui| {
        let r = ui.allocate_rect(screen, BLOCK);
        ui.painter().rect_filled(screen, 0.0, scrim());
        shut = r.clicked();
    });
    let w = (screen.width() - 96.0).min(ts(560.0));
    let key = egui::Id::new("project_sheet_h");
    let had = ctx.data(|d| d.get_temp::<f32>(key)).unwrap_or(300.0);
    let at = egui::pos2(screen.center().x - w / 2.0 - 24.0, (screen.center().y - had / 2.0).max(20.0));
    let was = st.sheet;
    let out = egui::Area::new(egui::Id::new("project_sheet")).sense(BLOCK).order(egui::Order::Foreground).fixed_pos(at).constrain(false).show(ctx, |ui| {
        float_frame().inner_margin(egui::Margin::symmetric(24.0, 20.0)).show(ui, |ui| {
            ui.set_width(w);
            ui.set_max_height(screen.height() - 70.0);
            egui::ScrollArea::vertical().drag_to_scroll(false).id_salt(("project_sheet_scroll", format!("{was:?}"))).max_height(screen.height() - 90.0).auto_shrink([false, true]).show(ui, |ui| {
                follow_focus(ui);
                shut |= sheet_body(ui, app, st, p.as_ref());
            });
            // the X sits in the corner, over the space the title leaves free
            let r = Rect::from_min_size(egui::pos2(ui.min_rect().right() - 32.0, ui.min_rect().top()), Vec2::splat(32.0));
            let mut corner = ui.new_child(egui::UiBuilder::new().max_rect(r));
            shut |= icon_button(&mut corner, Icon::Cross, FOG(), 32.0, "Close").clicked();
        });
    });
    let h = out.response.rect.height();
    if (h - had).abs() > 0.5 {
        ctx.data_mut(|d| d.insert_temp(key, h));
        ctx.request_discard("the sheet changed height");
    }
    let next = st.sheet != was;
    if (shut && !next) || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        st.sheet = Sheet::None;
        st.held.clear();
    }
}

fn title(ui: &mut Ui, s: &str) {
    let w = ui.available_width() - 44.0;
    block(ui, w, |ui| say(ui, strong(s, 22.0, CREAM())));
    ui.add_space(8.0);
}

/// The text box a sheet opens with gets the keyboard, once.
fn first_box(ui: &Ui, r: &egui::Response) {
    let key = egui::Id::new("project_sheet_focus");
    let now = ui.input(|i| i.time);
    let last = ui.ctx().data(|d| d.get_temp::<f64>(key)).unwrap_or(-10.0);
    if now - last > 1.5 {
        r.request_focus();
    }
    ui.ctx().data_mut(|d| d.insert_temp(key, now));
}

/// Returns true to close.
fn sheet_body(ui: &mut Ui, app: &mut App, st: &mut Page, p: Option<&Project>) -> bool {
    let mut done = false;
    match (st.sheet, p) {
        (Sheet::Link, _) => {
            title(ui, "Add a link");
            body(ui, "A web page, a shared document or a design the team should look at.");
            ui.add_space(8.0);
            let w = ui.available_width() - 24.0;
            let r = field(ui, &mut st.text, "https://", "Link", w);
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            first_box(ui, &r);
            ui.add_space(10.0);
            if button(ui, "Add link", true).clicked() || enter {
                match crate::project_files::link(&st.text) {
                    Ok(i) => {
                        add(app, st, vec![i]);
                        done = true;
                    }
                    Err(e) => app.say(e),
                }
            }
        }
        (Sheet::Secret, _) => {
            title(ui, "This looks like a password or key");
            let names: Vec<String> = st.held.iter().filter_map(|f| f.file_name()).map(|n| n.to_string_lossy().to_string()).collect();
            body(ui, &format!("{} was left out. Agents would be able to read it, and it could end up in what they send to Claude or ChatGPT.", crate::mail::names_list(&names)));
            ui.add_space(4.0);
            body(ui, "When the work needs a key, your chief asks you for it, and it goes in a file only the code reads.");
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                done = button(ui, "Leave it out", true).clicked();
                if button(ui, "Add it anyway", false).clicked() {
                    let f = std::mem::take(&mut st.held);
                    give(app, st, f, true);
                    done = true;
                }
            });
        }
        (Sheet::Goal, Some(p)) => {
            title(ui, "Change the goal");
            let r = area(ui, &mut st.text, 4, "", "The goal");
            first_box(ui, &r);
            ui.add_space(4.0);
            soft(ui, &format!("{} reads it again and starts over with the plan. Your files stay.", app.name_of(p.chief)));
            ui.add_space(10.0);
            if go(ui, "Save and read again", !st.text.trim().is_empty()) {
                app.project_goal(p.id, &st.text);
                done = true;
            }
        }
        (Sheet::Replan, Some(p)) => {
            title(ui, "What should be different?");
            let r = area(ui, &mut st.text, 3, "Skip the refunds for now, and add a page about me.", "What should be different");
            first_box(ui, &r);
            ui.add_space(4.0);
            soft(ui, &format!("{} writes a new plan from this one. You can also change the lines and the team yourself.", app.name_of(p.chief)));
            ui.add_space(10.0);
            if go(ui, "Write a new plan", !st.text.trim().is_empty()) {
                app.replan(p.id, &st.text);
                done = true;
            }
        }
        (Sheet::Limit, Some(p)) => {
            title(ui, "Spend at most");
            let (spent, _) = app.project_spent(p);
            dollars(ui, &mut st.usd, spent.max(0.5));
            ui.add_space(4.0);
            soft(ui, &format!("${spent:.2} is spent, and what's left is likely to cost {}.", guess_words(app.project_guess(p))));
            ui.add_space(10.0);
            if button(ui, "Save", true).clicked() {
                app.project_limit(p.id, st.usd);
                done = true;
            }
        }
        (Sheet::Wrap, Some(p)) => {
            title(ui, "Finish here?");
            let left = p.counted() - p.proven();
            body(ui, &format!("{} of {} are proven. {} left out, and the report says so. Everything that was made stays in the folder.", p.proven(), p.counted(), if left == 1 { "The other one is".to_string() } else { format!("The other {left} are") }));
            ui.add_space(10.0);
            if button(ui, "Finish and write the report", true).clicked() {
                app.wrap_up_project(p.id);
                done = true;
            }
        }
        (Sheet::Ahead, Some(p)) => {
            let n = p.stage;
            title(ui, &format!("Start stage {} anyway?", n + 1));
            body(ui, &format!("Stage {n} isn't proven yet: {}. What comes next would be built on something nobody has seen work.", p.stage_name(n)));
            ui.add_space(4.0);
            soft(ui, "Its open lines stay on the list and are still worked on.");
            ui.add_space(10.0);
            if button(ui, &format!("Start stage {}", n + 1), true).clicked() {
                app.go_on_without_stage(p.id);
                done = true;
            }
        }
        (Sheet::Forget, Some(p)) => {
            title(ui, &format!("Take {} off the street?", p.name));
            body(ui, "Any step in hand is stopped, and the plan and the talk are removed from Rookery. This can't be undone.");
            ui.add_space(4.0);
            body(ui, &format!("The folder stays where it is: {}", crate::project_files::show(&p.folder)));
            ui.add_space(10.0);
            if pill(ui, "Take it off", CORAL(), BG_PANEL()).clicked() {
                app.forget_project(p.id);
                st.view = View::Street;
                done = true;
            }
        }
        (Sheet::SaveTeam, Some(p)) => {
            title(ui, "Save this team");
            let w = ui.available_width() - 24.0;
            let r = field(ui, &mut st.text, "Shop crew", "Name of the team", w);
            first_box(ui, &r);
            ui.add_space(4.0);
            soft(ui, "It shows up under \u{201c}I pick\u{201d} and \u{201c}A mix\u{201d} when you start a new project.");
            ui.add_space(10.0);
            if button(ui, "Save", true).clicked() {
                app.save_team(p.id, &st.text);
                done = true;
            }
        }
        (Sheet::Line(n), Some(p)) if p.item(n).is_some() => done = line_sheet(ui, app, st, p, p.item(n).unwrap()),
        (Sheet::Hire(id), Some(p)) => done = p.hires.iter().find(|h| h.id == id).is_none_or(|h| hire_sheet(ui, app, st, p, h)),
        (Sheet::Cover(id), Some(p)) => done = p.hires.iter().find(|h| h.id == id).is_none_or(|h| cover_sheet(ui, app, p, h)),
        (Sheet::Aside(id), Some(p)) => done = p.hires.iter().find(|h| h.id == id).is_none_or(|h| aside_sheet(ui, app, st, p, h)),
        (Sheet::Bird(a), Some(p)) => done = bird_sheet(ui, app, st, p, a),
        _ => done = true,
    }
    done
}

fn part(ui: &mut Ui, k: &str, v: &str) {
    say(ui, strong(k, 14.5, FOG()));
    body(ui, v);
    ui.add_space(8.0);
}

/// Everything about one line: how it was tested and what came back.
fn line_sheet(ui: &mut Ui, app: &mut App, st: &mut Page, p: &Project, i: &Item) -> bool {
    let s = p.shown(i);
    let mut shut = false;
    ui.horizontal(|ui| {
        mark(ui, s);
        ui.label(strong(s.words(), 15.5, tint(s)));
    });
    ui.add_space(4.0);
    title(ui, &i.text);
    let (builder, tester) = (app.name_of(i.builder), app.name_of(i.tester));
    let now = match s {
        Shown::NotStarted if i.full => format!("Not started. {tester} does this last, when all the others are proven."),
        Shown::NotStarted if i.judge => format!("Not started. {builder} will build it, then you say whether it's right."),
        Shown::NotStarted => format!("Not started. {builder} will build it, then {tester} tests it."),
        Shown::Building if i.judge => format!("{builder} is on it now. You're shown it after that."),
        Shown::Building => format!("{builder} is on it now. {tester} tests it after that."),
        Shown::Testing => format!("{tester} is trying it, or is about to."),
        Shown::NeedsYou if p.waiting.iter().any(|w| w.line == Some(i.n)) => p.waiting.iter().find(|w| w.line == Some(i.n)).map(|w| format!("{} is waiting for you in its browser, on {}.", app.name_of(w.agent), w.site)).unwrap_or_default(),
        Shown::NeedsYou => "This is waiting for you.".into(),
        _ if i.with_chief => format!("You couldn't do what it needed, so {} is finding another way.", app.name_of(p.chief)),
        Shown::WaitingOnYou => "This comes after something that's waiting for you.".into(),
        Shown::NotWorking => format!("{builder} is fixing it, then {tester} tests it again. After three failed tries it comes to you. So far: {}.", i.tries.max(1)),
        Shown::Recheck => "It worked, and something behind it has changed since. It doesn't count until it's tested again.".into(),
        Shown::LeftOut => "Taken off the list. It isn't built or tested.".into(),
        Shown::Proven => String::new(),
    };
    if !now.is_empty() {
        body(ui, &now);
        ui.add_space(8.0);
    }
    if !i.problems.is_empty() && s != Shown::Proven {
        part(ui, if s == Shown::Recheck { "What changed" } else { "What's wrong" }, &i.problems.join("\n"));
    }
    if let Some(f) = i.proof.as_ref() {
        if s != Shown::Proven {
            hairline(ui);
            soft(ui, &format!("The last time it was proven, {}:", clock(f.at)));
            ui.add_space(4.0);
        }
        proof(ui, app, p, f);
    } else if !i.test.is_empty() && s != Shown::LeftOut {
        part(ui, "How it's tested", &i.test);
    }
    if !matches!(s, Shown::Proven | Shown::LeftOut) && p.goes_without_commands(i.n) {
        part(ui, "Commands", "This line needs a command, and you said no to those. You can change that under Folder.");
    }
    if !i.by.is_empty() {
        let names: Vec<String> = i.by.iter().map(|b| app.name_of(*b)).collect();
        part(ui, "Made by", &format!("{}{}", crate::mail::names_list(&names), if i.made.is_empty() { String::new() } else { format!(": {}", i.made) }));
    }
    if i.proof.is_some() {
        part(ui, "Kept in", &p.proof_name(i.n));
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
        if matches!(s, Shown::NeedsYou | Shown::WaitingOnYou) && button(ui, "See what's needed", true).clicked() {
            st.tab = Tab::Overview;
            shut = true;
        }
        if s == Shown::Proven && button(ui, "Test it again", false).clicked() {
            app.test_again(p.id, Some(i.n));
            app.say("It's tested again as the next step");
            shut = true;
        }
        if let Some((agent, run)) = i.runs.last().copied() {
            if button(ui, "See what changed", false).clicked() {
                crate::changes_ui::open(agent, run, None);
                shut = true;
            }
        }
        if i.proof.is_some() && button(ui, "Open the proof", false).clicked() {
            show_file(&p.desk().join(p.proof_name(i.n)), false);
        }
    });
    shut
}

/// The pictures, what the tester did and saw, and beside each claim the
/// output Rookery itself recorded.
fn proof(ui: &mut Ui, app: &App, p: &Project, f: &Proof) {
    let by = if f.by == 0 { "you".to_string() } else { app.name_of(f.by) };
    for pic in f.pics.iter().take(3) {
        if let Some(t) = crate::roomfiles::texture(ui.ctx(), &p.folder.join(pic)) {
            let size = t.size_vec2();
            let k = (ui.available_width() / size.x).min(ts(220.0) / size.y).min(1.0);
            ui.add(egui::Image::new((t.id(), size * k)).rounding(8.0));
            ui.add_space(8.0);
        }
    }
    for c in &f.checks {
        part(ui, &format!("What {by} did"), &c.did);
        part(ui, "What happened", &c.saw);
        if let Some(step) = f.steps.get(c.step).filter(|_| f.by != 0) {
            say(ui, strong("What Rookery recorded", 14.5, FOG()));
            code_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                code(ui, &crate::truncate(if step.detail.is_empty() { &step.what } else { &step.detail }, 400), CREAM());
                ui.add_space(4.0);
                code(ui, &crate::truncate(&c.quote, 600), FOG());
            });
            ui.add_space(8.0);
        }
    }
    part(ui, "Tested", &format!("{}, by {by}", clock(f.at)));
}

fn bird_sheet(ui: &mut Ui, app: &mut App, st: &mut Page, p: &Project, agent: u64) -> bool {
    let mut shut = false;
    let role = app.agent_by_id(agent).map(|a| a.role.clone()).unwrap_or_default();
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        face_of(ui, app, agent, ts(56.0));
        let w = ui.available_width() - 44.0;
        block(ui, w, |ui| {
            say(ui, strong(&app.name_of(agent), 22.0, CREAM()));
            soft(ui, &crate::truncate(&role, 120));
        });
    });
    ui.add_space(8.0);
    body(ui, &if agent == p.chief { "Runs the project. Hands out work, follows up, and builds nothing.".to_string() } else { p.member(agent).map(|m| format!("{}.", m.job.trim_end_matches('.'))).unwrap_or_default() });
    if p.state.started() {
        ui.add_space(6.0);
        part(ui, "Right now", &doing(p, agent));
        if let Some(s) = p.jobs().find(|j| j.agent == agent).and_then(|j| j.steps.last()) {
            code(ui, &crate::truncate(&format!("{} {}", s.what, s.detail), 140), FOG());
        }
        if let Some(u) = p.used.iter().find(|u| u.agent == agent) {
            soft(ui, &format!("{} so far", crate::project_files::used_words(u)));
        }
        let made: Vec<&Item> = p.items.iter().filter(|i| i.by.contains(&agent) || (i.builder == agent && !matches!(i.st, St::Todo | St::LeftOut) && !i.full)).collect();
        let tested: Vec<&Item> = p.items.iter().filter(|i| i.proof.as_ref().is_some_and(|f| f.by == agent)).collect();
        for (head, list) in [("Has worked on", made), ("Has tested", tested)] {
            if !list.is_empty() {
                h2(ui, head);
            }
            for i in list {
                row3(ui, 0.0, |ui| mark(ui, p.shown(i)), |ui| body(ui, &i.text), |_| {});
            }
        }
    }
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        if agent == p.chief && p.state.started() && button(ui, "Ask something", true).clicked() {
            st.tab = Tab::Chief;
            shut = true;
        }
        if let Some(k) = app.agents.iter().position(|a| a.id == agent) {
            if button(ui, &format!("Go to {}'s room", app.agents[k].name), false).clicked() {
                crate::home::step_in(app, k);
                shut = true;
            }
        }
    });
    shut
}
