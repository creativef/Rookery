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
    pause_card(ui, app, st, p);
    change_card(ui, app, p);
    for h in &p.hires {
        hire_card(ui, app, st, p, h);
    }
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
    for i in &p.items {
        let s = p.shown(i);
        let word = ui.painter().layout_no_wrap(s.words().into(), bold(14.5), tint(s));
        let d = ts(20.0);
        let ink = if s == Shown::LeftOut { FOG() } else { CREAM() };
        let w = (ui.available_width() - d - word.size().x - 40.0).max(80.0);
        let g = ui.painter().layout(i.text.clone(), plain(15.5), ink, w);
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
    if p.commands {
        ui.add_space(6.0);
        let mut on = true;
        said_switch(ui, &mut on, "They may run commands here without asking");
        if !on {
            if let Some(q) = app.projects.get_mut(p.id) {
                q.commands = false;
            }
            app.say("They ask again before running anything");
        }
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
            line(ui, "New", &i.text);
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
            line(ui, "Missing", &format!("Nobody here can {}. You choose what to do about it after you say yes.", h.skill));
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

/// A skill nobody here has: who is drafted for it, and the four ways on.
pub(crate) fn hire_card(ui: &mut Ui, app: &mut App, st: &mut Page, p: &Project, h: &Hire) {
    let lines: Vec<String> = h.items.iter().filter_map(|n| p.item(*n)).map(|x| format!("\u{201c}{}\u{201d}", crate::truncate(&x.text, 80))).collect();
    let full = p.team.len() + 1 >= TEAM_MAX;
    needs_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        say(ui, strong(&format!("Nobody here can {}", h.skill), 18.0, CREAM()));
        if !h.why.is_empty() {
            body(ui, &h.why);
        }
        if !lines.is_empty() {
            body(ui, &format!("Needed for {}.", crate::mail::names_list(&lines)));
        }
        ui.add_space(8.0);
        say(ui, strong(&if h.name.is_empty() { "A new agent could do it".to_string() } else { format!("A new agent could do it: {}", h.name) }, 16.0, CREAM()));
        body(ui, &h.job);
        if !h.told.is_empty() {
            body(ui, &format!("It would be told: {}", h.told));
        }
        ui.add_space(4.0);
        say(ui, rich(&format!("It runs on {}, works in this project's folder, and asks before any change outside projects. It stays in your house afterwards.", crate::creator::new_engine(app)), 14.5, legible(FOG())));
        if full {
            say(ui, rich("The house is full, so take someone off the team before you make a new agent.", 14.5, legible(FOG())));
        }
        ui.add_space(8.0);
        let mut what = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            // without a name, the person gives it one first
            if !full && !h.name.is_empty() && button(ui, "Create and add", true).clicked() {
                what = Some(Fill::Create { name: h.name.clone(), job: h.job.clone(), told: h.told.clone() });
            }
            if !full && button(ui, "Edit first", h.name.is_empty()).clicked() {
                st.hire = (h.name.clone(), h.job.clone(), h.told.clone());
                st.sheet = Sheet::Hire(h.id);
            }
            if button(ui, "Use someone I have", false).clicked() {
                st.sheet = Sheet::Cover(h.id);
            }
            if button(ui, "Go without", false).clicked() {
                what = Some(Fill::Without);
            }
        });
        if let Some(w) = what {
            fill(app, p, h, w);
        }
    });
    ui.add_space(10.0);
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
    go(ui, "Add to the team", ok) && {
        let (name, job, told) = st.hire.clone();
        fill(app, p, h, Fill::Create { name, job, told })
    }
}

fn cover_sheet(ui: &mut Ui, app: &mut App, p: &Project, h: &Hire) -> bool {
    title(ui, &format!("Who should {}?", h.skill));
    let full = p.team.len() + 1 >= TEAM_MAX;
    let list: Vec<(u64, String)> = app.agents.iter().filter(|a| !a.archived && a.provider.is_real() && a.id != p.chief && (!full || p.member(a.id).is_some())).map(|a| (a.id, a.role.clone())).collect();
    if list.is_empty() {
        soft(ui, "There's nobody else yet.");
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
        if a.kind == AskKind::Do && !a.items.is_empty() && waits > 0 {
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
        let hint = match a.kind {
            AskKind::Do => "Paste a key or add a note, if there is one",
            AskKind::Decide => "Your answer",
            AskKind::Judge => "What should be different?",
            AskKind::Stuck => "A hint, if you have one",
            AskKind::Allow { .. } => "",
            AskKind::Look | AskKind::CheckIn => "Anything to change?",
        };
        if !hint.is_empty() {
            area(ui, st.words.entry(a.id).or_default(), 1, hint, &format!("{}: {hint}", a.title));
            if a.kind == AskKind::Do {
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
                AskKind::Do => press(ui, "I've done this", true, Reply::Done),
                AskKind::Decide => press(ui, "Answer", true, Reply::Done),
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
            if matches!(a.kind, AskKind::Do | AskKind::Decide | AskKind::Stuck) && button(ui, &format!("Ask {}", app.name_of(p.chief)), false).clicked() {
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
        who_head(ui, app, p.chief, &format!("{} is finished", p.name), &format!("{} of {} proven, {} spent.", p.proven(), p.counted(), spent_words(app, p)));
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
        Shown::NeedsYou => "This is waiting for you.".into(),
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
