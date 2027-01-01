// Rookery — the command palette (Cmd/Ctrl+K): jump to a page, run an action,
// or open an agent. Also owns the global keyboard shortcuts.

use egui::{Align2, RichText, Vec2};

use crate::model::{App, Tab_};
use crate::theme::*;

#[derive(Clone, Copy)]
pub(crate) enum Cmd {
    Goto(Tab_),
    OpenAgent(u64),
    OpenRoom(u64),
    OpenPage(u64),
    /// A message found by search: in an agent's chat (agent id) or a room
    /// (room id), and the message's id.
    FoundInChat(u64, u64),
    FoundInRoom(u64, u64),
    NewAgent,
    NewProject,
    OpenProject(u64),
    RunWorkflow,
    NewSideThread,
    NewConvo(u64),
    ToggleCalm,
    /// A Library tab: Skills 0, Connections 1, Backups 2, Tables 3, Shared files 4.
    Shelf(u8),
    ReplayWelcome,
    Diagnostics,
    Setting(usize),
}

pub(crate) struct Item {
    pub(crate) label: String,
    hint: String,
    pub(crate) cmd: Cmd,
}

pub(crate) fn items(app: &App) -> Vec<Item> {
    let mut v = vec![
        Item { label: "Home".into(), hint: "the house".into(), cmd: Cmd::Goto(Tab_::Agents) },
        Item { label: "Rooms".into(), hint: "the house".into(), cmd: Cmd::Goto(Tab_::Channels) },
        Item { label: "Projects".into(), hint: "the street".into(), cmd: Cmd::Goto(Tab_::Projects) },
        Item { label: "Work, today".into(), hint: "Work".into(), cmd: Cmd::Goto(Tab_::Tasks) },
        Item { label: "Schedule".into(), hint: "Work".into(), cmd: Cmd::Goto(Tab_::Schedule) },
        Item { label: "Workflows".into(), hint: "Work".into(), cmd: Cmd::Goto(Tab_::Workflows) },
        Item { label: "Costs".into(), hint: "Work".into(), cmd: Cmd::Goto(Tab_::Usage) },
        Item { label: "Skills".into(), hint: "Library".into(), cmd: Cmd::Shelf(0) },
        Item { label: "Pages".into(), hint: "Library".into(), cmd: Cmd::Shelf(5) },
        Item { label: "Brand voice".into(), hint: "Library".into(), cmd: Cmd::Shelf(6) },
        Item { label: "Shared files".into(), hint: "Library".into(), cmd: Cmd::Shelf(4) },
        Item { label: "Tables".into(), hint: "Library".into(), cmd: Cmd::Shelf(3) },
        Item { label: "Add-ons".into(), hint: "Library".into(), cmd: Cmd::Shelf(1) },
        Item { label: "Backups".into(), hint: "Library".into(), cmd: Cmd::Shelf(2) },
        Item { label: "Browsers".into(), hint: "Library".into(), cmd: Cmd::Goto(Tab_::Browser) },
        Item { label: "Settings".into(), hint: "".into(), cmd: Cmd::Goto(Tab_::Settings) },
        Item { label: "New agent".into(), hint: "action".into(), cmd: Cmd::NewAgent },
        Item { label: "New project".into(), hint: "action".into(), cmd: Cmd::NewProject },
        Item { label: "Run the workflow".into(), hint: "automation".into(), cmd: Cmd::RunWorkflow },
        Item {
            label: if app.calm {
                "Turn calm motion off".into()
            } else {
                "Turn calm motion on".into()
            },
            hint: "appearance".into(),
            cmd: Cmd::ToggleCalm,
        },
        Item { label: "Show the welcome tour".into(), hint: "help".into(), cmd: Cmd::ReplayWelcome },
        Item { label: "Save diagnostics".into(), hint: "help".into(), cmd: Cmd::Diagnostics },
    ];
    if let Some(a) = app.agents.get(app.selected) {
        v.push(Item { label: format!("New conversation with {}", a.name), hint: "agent".into(), cmd: Cmd::NewConvo(a.id) });
        if !a.provider.is_real() {
            v.push(Item { label: "Start a side thread".into(), hint: "agent".into(), cmd: Cmd::NewSideThread });
        }
    }
    for p in &app.projects.list {
        v.push(Item { label: p.name.clone(), hint: "project".into(), cmd: Cmd::OpenProject(p.id) });
    }
    for a in &app.agents {
        if !a.archived {
            v.push(Item {
                label: format!("Open {}", a.name),
                hint: a.handle.clone(),
                cmd: Cmd::OpenAgent(a.id),
            });
        }
    }
    for r in &app.channels {
        v.push(Item { label: format!("Open # {}", r.name.trim_start_matches('#').trim()), hint: "room".into(), cmd: Cmd::OpenRoom(r.id) });
    }
    for p in &app.pages {
        v.push(Item { label: format!("Open page {}", p.title), hint: "page".into(), cmd: Cmd::OpenPage(p.id) });
    }
    v
}

/// The most messages search lists, newest first.
const FOUND_MAX: usize = 30;

/// Messages in every agent's chat and every room that contain `q` (any
/// case), newest first. The label is the words around the match.
pub(crate) fn found(app: &App, q: &str) -> Vec<Item> {
    let q = q.trim().to_lowercase();
    if q.chars().count() < 2 {
        return Vec::new();
    }
    let mut hits: Vec<(u64, Item)> = Vec::new();
    for a in app.agents.iter().filter(|a| !a.archived) {
        for m in a.messages.iter().chain(a.convos.iter().flat_map(|c| c.messages.iter())) {
            if let Some(snip) = around(&m.text, &q) {
                hits.push((m.id, Item { label: snip, hint: format!("chat with {}", a.name), cmd: Cmd::FoundInChat(a.id, m.id) }));
            }
        }
    }
    for r in &app.channels {
        for m in r.messages.iter().rev() {
            if let Some(snip) = around(&m.text, &q) {
                let who = if m.who.is_empty() { String::new() } else { format!("{}, ", m.who) };
                hits.push((m.id, Item { label: snip, hint: format!("{who}# {}", r.name.trim_start_matches('#').trim()), cmd: Cmd::FoundInRoom(r.id, m.id) }));
            }
        }
    }
    // pages: their words, not just their titles
    for p in &app.pages {
        if let Some(snip) = around(&p.words(), &q) {
            hits.push((u64::MAX - p.id, Item { label: snip, hint: format!("page {}", p.title), cmd: Cmd::OpenPage(p.id) }));
        }
    }
    // ids grow with time, so the highest are the newest
    hits.sort_by(|a, b| b.0.cmp(&a.0));
    hits.into_iter().take(FOUND_MAX).map(|(_, it)| it).collect()
}

/// One line of the message around the first match, or None.
fn around(text: &str, q: &str) -> Option<String> {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    // one lower-case letter for each letter, so a count of letters in `low`
    // is the same count in `flat` (full lower-casing turns "İ" into two)
    let low: String = flat.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect();
    let at = low.find(q)?;
    let at_char = low[..at].chars().count();
    let chars: Vec<char> = flat.chars().collect();
    let from = at_char.saturating_sub(24);
    let to = (at_char + q.chars().count() + 40).min(chars.len());
    let mut s: String = chars[from..to].iter().collect();
    if from > 0 {
        s = format!("\u{2026}{}", s.trim_start());
    }
    if to < chars.len() {
        s = format!("{}\u{2026}", s.trim_end());
    }
    Some(s)
}

/// Bring a found message into view and ring it for a moment, then let go.
pub fn glow_found(ui: &egui::Ui, rect: egui::Rect, id: u64, jump: &mut Option<u64>) {
    ui.scroll_to_rect(rect, Some(egui::Align::Center));
    ui.painter().rect_stroke(rect.expand(4.0), R_INNER, egui::Stroke::new(1.5_f32, AMBER()));
    let t = ui.ctx().input(|i| i.time);
    let key = egui::Id::new(("jump", id));
    let started = ui.ctx().data_mut(|d| *d.get_temp_mut_or_insert_with(key, || t));
    if t - started > 2.5 {
        *jump = None;
        ui.ctx().data_mut(|d| d.remove::<f64>(key));
    } else {
        ui.ctx().request_repaint();
    }
}

fn apply(app: &mut App, cmd: Cmd) {
    match cmd {
        Cmd::Goto(t) => {
            app.tab = t;
            // Home is the whole house, not the agent last opened
            if t == Tab_::Agents {
                app.house.in_agent = false;
            }
            if t == Tab_::Projects {
                crate::projects_ui::street_view(app);
            }
        }
        Cmd::OpenAgent(id) => {
            if let Some(i) = app.agents.iter().position(|a| a.id == id) {
                app.selected = i;
                app.tab = Tab_::Agents;
                app.agents[i].unread = 0;
            }
        }
        Cmd::OpenRoom(id) => {
            if let Some(i) = app.channels.iter().position(|r| r.id == id) {
                app.selected_channel = i;
                app.tab = Tab_::Channels;
            }
        }
        Cmd::OpenPage(id) => crate::pages_ui::open(app, id),
        Cmd::FoundInChat(agent, mid) => {
            apply(app, Cmd::OpenAgent(agent));
            app.show_chat_message(app.selected, mid);
        }
        Cmd::FoundInRoom(room, mid) => {
            apply(app, Cmd::OpenRoom(room));
            app.board_ui.jump_to = Some(mid);
        }
        Cmd::NewProject => crate::projects_ui::new_project(app),
        Cmd::OpenProject(id) => crate::projects_ui::open(app, id),
        Cmd::NewAgent => {
            app.tab = Tab_::Agents;
            crate::creator::open_draft(app);
        }
        Cmd::RunWorkflow => {
            app.tab = Tab_::Workflows;
            crate::workflows::run_now(app);
        }
        Cmd::NewSideThread if app.agents.is_empty() => app.say("Make an agent first"),
        Cmd::NewConvo(id) => {
            if let Some(i) = app.agents.iter().position(|a| a.id == id) {
                crate::home::step_in(app, i);
                app.new_convo(i);
            }
        }
        Cmd::NewSideThread => {
            let idx = app.selected.min(app.agents.len().saturating_sub(1));
            app.tab = Tab_::Agents;
            app.right_tab = 1;
            app.start_side_thread(idx);
        }
        Cmd::ToggleCalm => {
            app.calm = !app.calm;
            app.say(if app.calm { "Calm motion on" } else { "Calm motion off" });
        }
        Cmd::Shelf(n) => {
            app.tab = Tab_::Library;
            crate::library::PAGE.with(|c| c.set(n));
        }
        Cmd::ReplayWelcome => app.onboarded = false,
        Cmd::Diagnostics => app.show_diag = true,
        Cmd::Setting(n) => {
            app.tab = Tab_::Settings;
            app.settings_section = n;
            app.settings_query = app.palette_query.clone();
        }
    }
}

pub fn handle_shortcuts(ctx: &egui::Context, app: &mut App) {
    let (cmd, k, n, esc) = ctx.input(|i| {
        (
            i.modifiers.command,
            i.key_pressed(egui::Key::K),
            i.key_pressed(egui::Key::N),
            i.key_pressed(egui::Key::Escape),
        )
    });

    if cmd && k {
        app.palette_open = !app.palette_open;
        if app.palette_open {
            app.palette_query.clear();
            app.palette_sel = 0;
            app.palette_focus = true;
        }
    }
    // Cmd+, and Cmd+F (the menu bar takes these first on a Mac; this is the
    // same thing for when it doesn't)
    if cmd && ctx.input(|i| i.key_pressed(egui::Key::Comma)) {
        crate::macmenu::run(ctx, app, crate::macmenu::Cmd::Settings);
    }
    if cmd && ctx.input(|i| i.key_pressed(egui::Key::F)) {
        crate::macmenu::run(ctx, app, crate::macmenu::Cmd::Find);
    }
    let shift = ctx.input(|i| i.modifiers.shift);
    if cmd && n && !shift {
        app.tab = Tab_::Agents;
        crate::creator::open_draft(app);
    }
    if cmd && n && shift {
        crate::macmenu::run(ctx, app, crate::macmenu::Cmd::NewRoom);
    }
    if cmd {
        // in the order of the house's menu: Home, Rooms, Projects, Work,
        // Library, then Work's own pages, then Settings
        let pages = [
            Tab_::Agents,
            Tab_::Channels,
            Tab_::Projects,
            Tab_::Tasks,
            Tab_::Library,
            Tab_::Schedule,
            Tab_::Workflows,
            Tab_::Usage,
            Tab_::Settings,
        ];
        let keys = [
            egui::Key::Num1,
            egui::Key::Num2,
            egui::Key::Num3,
            egui::Key::Num4,
            egui::Key::Num5,
            egui::Key::Num6,
            egui::Key::Num7,
            egui::Key::Num8,
            egui::Key::Num9,
        ];
        for (i, key) in keys.iter().enumerate() {
            if ctx.input(|inp| inp.key_pressed(*key)) {
                if let Some(t) = pages.get(i) {
                    app.tab = *t;
                    // Home and Rooms open at their start: the house, the list
                    match t {
                        Tab_::Agents => app.house.in_agent = false,
                        Tab_::Channels => app.house.room_list = true,
                        Tab_::Projects => crate::projects_ui::street_view(app),
                        _ => {}
                    }
                }
            }
        }
    }
    if esc && app.palette_open {
        app.palette_open = false;
    }
}

pub fn window(ctx: &egui::Context, app: &mut App) {
    if !app.palette_open {
        return;
    }
    let mut chosen: Option<Cmd> = None;
    let mut close = false;
    // Dim everything behind the palette, and keep the pointer off it (no
    // hover tips from the rows behind); a click outside closes it.
    egui::Area::new(egui::Id::new("palette_dim")).sense(crate::widgets::BLOCK)
        .order(egui::Order::Middle)
        .fixed_pos(egui::Pos2::ZERO)
        .show(ctx, |ui| {
            let screen = ctx.screen_rect();
            let r = ui.allocate_rect(screen, crate::widgets::BLOCK);
            ui.painter().rect_filled(screen, 0.0, crate::theme::scrim());
            if r.clicked() {
                close = true;
            }
        });

    egui::Area::new(egui::Id::new("palette_area")).sense(crate::widgets::BLOCK)
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 96.0))
        .show(ctx, |ui| {
            crate::theme::float_frame()
                .inner_margin(egui::Margin::symmetric(18.0, 14.0))
                .show(ui, |ui| {
                    ui.set_width(560.0);
                    let r = crate::widgets::add_named_text(ui, 
                        egui::TextEdit::singleline(&mut app.palette_query)
                            .desired_width(f32::INFINITY)
                            .hint_text("Search messages, or type a page, agent, room or command\u{2026}")
                            .font(crate::theme::text_font(14.0))
                            .id(egui::Id::new("palette_input")), "Command");
                    if app.palette_focus {
                        r.request_focus();
                        app.palette_focus = false;
                    }
                    ui.add_space(6.0);

                    let mut all = items(app);
                    let q = app.palette_query.to_lowercase();
                    all.retain(|it| q.is_empty() || it.label.to_lowercase().contains(&q) || it.hint.to_lowercase().contains(&q));
                    // then what was said: every chat and every room
                    // settings and help, by the words people use
                    if !q.trim().is_empty() {
                        for (n, (name, _, words)) in crate::settings::SECTIONS.iter().enumerate() {
                            if n != crate::settings::HELP && (name.to_lowercase().contains(&q) || words.contains(q.as_str())) {
                                all.push(Item { label: format!("Settings: {name}"), hint: "setting".into(), cmd: Cmd::Setting(n) });
                            }
                        }
                        for i in crate::help::matching(&q) {
                            all.push(Item { label: format!("Help: {}", crate::help::TOPICS[i].0), hint: "help".into(), cmd: Cmd::Setting(crate::settings::HELP) });
                        }
                    }
                    let commands = all.len();
                    all.extend(found(app, &q));
                    let filtered: Vec<&Item> = all.iter().collect();

                    if filtered.is_empty() {
                        ui.label(RichText::new("No matches").color(DIM()).size(crate::theme::ts(11.0)));
                    }

                    let mut sel = app.palette_sel.min(filtered.len().saturating_sub(1));
                    egui::ScrollArea::vertical().max_height((ctx.screen_rect().height() - 220.0).max(160.0)).auto_shrink([false, true]).show(ui, |ui| {
                    for (i, it) in filtered.iter().enumerate() {
                        let said = i >= commands;
                        if i == commands && !q.is_empty() {
                            ui.add_space(4.0);
                            ui.label(RichText::new("In your chats and rooms").color(DIM()).size(crate::theme::ts(10.5)));
                        }
                        let on = i == sel;
                        // a found message: what was said (wrapping at large text), then where
                        let said_g = said.then(|| ui.painter().layout(it.label.clone(), crate::theme::text_font(12.0), CREAM(), ui.available_width() - 20.0));
                        let hint_h = ui.fonts(|f| f.row_height(&crate::theme::text_font(10.5)));
                        let (rect, resp) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), said_g.as_ref().map_or(30.0, |g| g.rect.height() + hint_h + 16.0)),
                            egui::Sense::click(),
                        );
                        crate::widgets::named(ui, &resp, egui::WidgetType::SelectableLabel, &it.label, Some(on));
                        if on || resp.hovered() {
                            ui.painter().rect_filled(
                                rect,
                                egui::Rounding::same(R_INNER),
                                BG_CARD(),
                            );
                        }
                        if let Some(g) = said_g {
                            let h = g.rect.height();
                            ui.painter().galley(rect.left_top() + Vec2::new(10.0, 6.0), g, CREAM());
                            ui.painter().text(rect.left_top() + Vec2::new(10.0, 8.0 + h), Align2::LEFT_TOP, &it.hint, crate::theme::text_font(10.5), AMBER());
                        } else {
                            ui.painter().text(
                                rect.left_center() + Vec2::new(10.0, 0.0),
                                Align2::LEFT_CENTER,
                                &it.label,
                                crate::theme::text_font(12.0),
                                CREAM(),
                            );
                            ui.painter().text(
                                rect.right_center() - Vec2::new(10.0, 0.0),
                                Align2::RIGHT_CENTER,
                                &it.hint,
                                crate::theme::text_font(10.0),
                                DIM(),
                            );
                        }
                        if on && (ui.input(|i| i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::ArrowUp))) {
                            resp.scroll_to_me(None);
                        }
                        if resp.clicked() {
                            chosen = Some(it.cmd);
                        }
                    }
                    });

                    let down = ui.input(|i| i.key_pressed(egui::Key::ArrowDown));
                    let up = ui.input(|i| i.key_pressed(egui::Key::ArrowUp));
                    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
                    if !filtered.is_empty() {
                        if down {
                            sel = (sel + 1) % filtered.len();
                        }
                        if up {
                            sel = (sel + filtered.len() - 1) % filtered.len();
                        }
                    }
                    app.palette_sel = sel;
                    if enter {
                        if let Some(it) = filtered.get(sel) {
                            chosen = Some(it.cmd);
                        }
                    }
                    if esc {
                        close = true;
                    }
                });
        });

    if let Some(cmd) = chosen {
        apply(app, cmd);
        close = true;
    }
    if close {
        app.palette_open = false;
    }
}

#[cfg(test)]
mod search_tests {
    #[test]
    fn a_snippet_never_cuts_a_letter_in_any_script() {
        let turkish = format!("{} needle here", "İ".repeat(60));
        assert!(around(&turkish, "needle").unwrap().contains("needle"));
        assert!(around("🙂🙂🙂 a 🦜 needle 🙂 after", "needle").unwrap().contains("🦜 needle"));
        let combining = format!("{} needle e\u{301}", "e\u{301}".repeat(40));
        assert!(around(&combining, "needle").unwrap().contains("needle"));
        assert!(around("İİİ NEEDLE", "needle").unwrap().contains("NEEDLE"));
    }

    use super::*;

    #[test]
    fn the_palette_finds_words_in_every_chat_and_room_and_lists_rooms() {
        let mut app = App::demo();
        let a = app.agents.iter().position(|a| !a.archived).unwrap();
        let aid = app.agents[a].id;
        let mid = app.agents[a].messages.last().map(|m| m.id).unwrap_or(0) + 9000;
        let mut m = app.agents[a].messages.last().cloned().unwrap();
        m.id = mid;
        m.text = "The Zanzibar invoice is ready for you to check, all twelve lines.".into();
        app.agents[a].messages.push(m);
        let rid = app.channels[0].id;
        let mut rm = app.channels[0].messages.last().cloned().unwrap();
        rm.id = mid + 1;
        rm.text = "We should send the zanzibar note on Monday.".into();
        app.channels[0].messages.push(rm);

        let hits = found(&app, "ZANZIBAR");
        assert_eq!(hits.len(), 2, "one in a chat, one in a room, any case");
        assert!(matches!(hits[0].cmd, Cmd::FoundInRoom(r, m) if r == rid && m == mid + 1), "newest first");
        assert!(matches!(hits[1].cmd, Cmd::FoundInChat(x, m) if x == aid && m == mid));
        assert!(hits.iter().all(|h| h.label.to_lowercase().contains("zanzibar")));
        assert!(found(&app, "z").is_empty(), "one letter finds nothing");

        apply(&mut app, hits[1].cmd);
        assert!(app.tab == Tab_::Agents && app.agents[app.selected].id == aid);
        assert_eq!(app.board_ui.jump_to, Some(mid), "the chat scrolls to it");
        apply(&mut app, hits[0].cmd);
        assert!(app.tab == Tab_::Channels && app.channels[app.selected_channel].id == rid);

        let rooms: Vec<String> = items(&app).into_iter().filter(|i| matches!(i.cmd, Cmd::OpenRoom(_))).map(|i| i.label).collect();
        assert_eq!(rooms.len(), app.channels.len());
    }

    #[test]
    fn a_long_message_is_cut_around_the_match_without_breaking_a_letter() {
        let long = format!("{} caf\u{e9} cr\u{e8}me needle {}", "word ".repeat(40), "tail ".repeat(40));
        let s = around(&long, "needle").unwrap();
        assert!(s.contains("needle") && s.starts_with('\u{2026}') && s.ends_with('\u{2026}'));
        assert!(s.chars().count() < 80);
    }
}

#[cfg(test)]
mod shortcut_tests {
    use crate::model::{App, Tab_};

    fn press(app: &mut App, key: egui::Key) {
        let ctx = egui::Context::default();
        let mut input = egui::RawInput::default();
        input.modifiers = egui::Modifiers::COMMAND;
        input.events = vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND }];
        let _ = ctx.run(input, |ctx| super::handle_shortcuts(ctx, app));
    }

    /// Cmd 1–9 follow the house's menu; Cmd 1 goes back to the house
    /// itself, Cmd 2 to the list of rooms.
    #[test]
    fn cmd_numbers_follow_the_house_menu() {
        let mut app = App::demo();
        app.onboarded = true;
        let want = [Tab_::Agents, Tab_::Channels, Tab_::Projects, Tab_::Tasks, Tab_::Library, Tab_::Schedule, Tab_::Workflows, Tab_::Usage, Tab_::Settings];
        let keys = [egui::Key::Num1, egui::Key::Num2, egui::Key::Num3, egui::Key::Num4, egui::Key::Num5, egui::Key::Num6, egui::Key::Num7, egui::Key::Num8, egui::Key::Num9];
        for (k, t) in keys.iter().zip(want) {
            press(&mut app, *k);
            assert!(app.tab == t, "{k:?}");
        }
        app.tab = Tab_::Agents;
        app.house.in_agent = true;
        press(&mut app, egui::Key::Num1);
        assert!(!app.house.in_agent, "Cmd 1 shows the house");
        app.house.room_list = false;
        press(&mut app, egui::Key::Num2);
        assert!(app.house.room_list, "Cmd 2 shows the list of rooms");
    }
}
