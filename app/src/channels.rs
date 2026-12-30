// Rookery — shared channel chats.
//
// Several agents in one room, one clear owner of the current task, and the
// buttons that keep it from becoming a free-for-all: stop, resume, hand over,
// archive, restore.

use egui::{Align, Color32, Layout, RichText, Vec2};

use crate::icons::Icon;
use crate::model::{App, MsgKind, Speaker};
use crate::theme::*;
use crate::widgets::*;

pub fn screen(ui: &mut egui::Ui, app: &mut App) {
    let room_w = (ui.available_width() * 0.26).clamp(210.0, 288.0);

    egui::SidePanel::left("rooms")
        .resizable(false)
        .exact_width(room_w)
        .show_separator_line(false)
        .frame(crate::theme::beside_frame(false))
        .show_inside(ui, |ui| {
            crate::theme::side_card(ui, |ui| rooms(ui, app));
        });

    // the room's board, beside the chat; on a narrow window it takes the
    // chat's place until it's closed again
    let room = app.selected_channel.min(app.channels.len().saturating_sub(1));
    let board_side = (app.board_open || app.files_open) && !app.channels.is_empty();
    crate::roomfiles::preview(ui.ctx());
    // with slack around the edge, so resizing near it doesn't flip the
    // board between beside the chat and in its place
    let wide = crate::theme::with_slack(!app.board_ui.narrow, ui.available_width(), 880.0);
    app.board_ui.narrow = !wide;
    if board_side && wide {
        let board_w = (ui.available_width() * 0.30).clamp(260.0, 360.0);
        egui::SidePanel::right("board")
            .resizable(false)
            .exact_width(board_w + crate::theme::GUTTER)
            .show_separator_line(false)
            .frame(crate::theme::beside_frame(true))
            .show_inside(ui, |ui| {
                crate::theme::side_card(ui, |ui| {
                    if app.files_open {
                        crate::roomfiles::panel(ui, app, room)
                    } else {
                        crate::board::panel(ui, app, room)
                    }
                });
            });
    }
    egui::CentralPanel::default()
        .frame(egui::Frame::none().fill(BG_PANEL()))
        .show_inside(ui, |ui| {
            if board_side && !wide {
                panel_frame(BG_PANEL()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(ui.available_height());
                    if app.files_open {
                        crate::roomfiles::panel(ui, app, room);
                    } else {
                        crate::board::panel(ui, app, room);
                    }
                });
                return;
            }
            if app.channels.is_empty() {
                ui.add_space(4.0);
                crate::teach::rooms(ui, app);
                return;
            }
            room_body(ui, app);
        });
}

fn rooms(ui: &mut egui::Ui, app: &mut App) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Rooms").color(CREAM()).size(crate::theme::ts(16.0)).family(crate::theme::strong_family()));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if crate::icons::icon_button(ui, Icon::Plus, IRIS(), 22.0, "Open a new room").clicked() && app.room_form.is_none() {
                app.open_new_room();
            }
        });
    });
    ui.label(
        RichText::new("One room where several agents talk together.")
            .color(DIM())
            .size(crate::theme::ts(11.0)),
    );
    ui.add_space(6.0);
    room_sheet(ui.ctx(), app);

    egui::ScrollArea::vertical().drag_to_scroll(false)
        .id_salt("room_list")
        .auto_shrink([false, false])
        .show(ui, |ui| { crate::widgets::follow_focus(ui);
            for i in 0..app.channels.len() {
                let ch = &app.channels[i];
                let on = app.selected_channel == i && app.tab == crate::model::Tab_::Channels;
                let fill = if on { BG_PANEL() } else { Color32::TRANSPARENT };
                let row = egui::Frame::none()
                    .fill(fill)
                    .rounding(R_CARD)
                    .inner_margin(egui::Margin::symmetric(8.0, 7.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(&ch.name)
                                            .color(if ch.archived { DIM() } else { CREAM() })
                                            .size(crate::theme::ts(13.5)),
                                    );
                                    if ch.unread > 0 {
                                        let (badge, _) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                                        ui.painter().circle_filled(badge.center(), 7.0, AMBER());
                                        ui.painter().text(
                                            badge.center(),
                                            egui::Align2::CENTER_CENTER,
                                            format!("{}", ch.unread.min(9)),
                                            crate::theme::text_font(9.0),
                                            BG_DEEP(),
                                        );
                                    }
                                });
                                ui.label(RichText::new(&ch.topic).color(DIM()).size(crate::theme::ts(11.0)));
                            });
                        });
                        ui.add_space(3.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = -4.0;
                            for m in ch.members.iter().take(4) {
                                if let Some(a) = app.agent_by_id(*m) {
                                    let (r, _) = ui.allocate_exact_size(Vec2::splat(17.0), egui::Sense::hover());
                                    crate::icons::draw_avatar(ui.painter(), r, a.seed, a.palette);
                                }
                            }
                            ui.add_space(8.0);
                            // everyone answering is the usual way: only the exception is said
                            if ch.everyone {
                            } else if let Some(owner) = ch.owner {
                                if let Some(a) = app.agent_by_id(owner) {
                                    ui.label(
                                        RichText::new(format!("{} answers", a.name))
                                            .color(FOG())
                                            .size(crate::theme::ts(11.0)),
                                    );
                                }
                            }
                        });
                    })
                    .response;
                let row = ui.interact(row.rect, egui::Id::new(("room_row", app.channels[i].id)), egui::Sense::click());
                crate::widgets::named(ui, &row, egui::WidgetType::SelectableLabel, &format!("Room {}", app.channels[i].name), Some(app.selected_channel == i));
                if row.clicked() {
                    app.selected_channel = i;
                    app.channels[i].unread = 0;
                }
                row.context_menu(|ui| {
                    ui.set_min_width(180.0);
                    if ui.button("Edit room...").clicked() {
                        app.selected_channel = i;
                        app.open_edit_room(i);
                        ui.close_menu();
                    }
                    if ui.add_enabled(app.channels[i].unread > 0, egui::Button::new("Mark as read")).clicked() {
                        app.channels[i].unread = 0;
                        ui.close_menu();
                    }
                    ui.separator();
                    let archived = app.channels[i].archived;
                    if ui.button(if archived { "Restore room" } else { "Archive room" }).clicked() {
                        app.channels[i].archived = !archived;
                        app.say(if archived { "Room restored with its history" } else { "Room archived; history kept" });
                        ui.close_menu();
                    }
                });
                ui.add_space(3.0);
            }
        });
}

pub(crate) fn room_body(ui: &mut egui::Ui, app: &mut App) {
    let i = app.selected_channel.min(app.channels.len().saturating_sub(1));
    // files dropped anywhere on the room go to its message box
    crate::roomfiles::drops(ui.ctx(), app, ui.max_rect());
    let (name, topic, archived, members, everyone) = {
        let c = &app.channels[i];
        (c.name.clone(), c.topic.clone(), c.archived, c.members.clone(), c.everyone)
    };
    // Who is answering right now, and how many are still to go.
    let cid = app.channels[i].id;
    let answering: Option<String> = app
        .room_jobs
        .values()
        .find(|(c, _)| *c == cid)
        .and_then(|(_, a)| app.agent_by_id(*a).map(|a| a.name.clone()));
    let to_go = app.channels[i].round.len();

    crate::theme::full_card(ui, |ui| {
        // the buttons on the right keep their room; when the title would get
        // less than a short name's width, they move to a row of their own
        let buttons_w = ui
            .ctx()
            .data(|d| d.get_temp::<f32>(egui::Id::new("room_header_buttons")))
            .unwrap_or(crate::theme::ts(14.0) * 36.0);
        let narrow = ui.available_width() - 50.0 - buttons_w - 16.0 < 200.0;
        let mut buttons = |ui: &mut egui::Ui| {
            // on a narrow panel the buttons wrap onto a second row rather
            // than run out of the panel
            let mut body = |ui: &mut egui::Ui| {
                // "…": edit, save, archive
                let more = crate::icons::icon_button(ui, Icon::More, FOG(), 30.0, "More: board, files, night shift, save, archive");
                let menu_id = ui.make_persistent_id("room_more");
                let save_id = ui.make_persistent_id("room_more_save");
                if more.clicked() {
                    ui.memory_mut(|m| m.toggle_popup(menu_id));
                    ui.ctx().data_mut(|d| d.insert_temp(save_id, false));
                }
                egui::popup::popup_below_widget(ui, menu_id, &more, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
                    if ui.ctx().data(|d| d.get_temp::<bool>(save_id)).unwrap_or(false) {
                        crate::export::panel(ui, app, crate::export::Target::Room(i));
                        return;
                    }
                    ui.set_min_width(220.0);
                    // the board and the files also wait in the scene, on the
                    // wall and on the table; here they are for the keyboard
                    let n = app.channels[i].board.len();
                    let board_word = if app.board_open && !app.files_open { "Hide the board".to_string() } else if n == 0 { "Show the board".to_string() } else { format!("Show the board ({n} notes)") };
                    if crate::shell::menu_item(ui, Icon::Board, &board_word, CREAM()) {
                        app.board_open = !(app.board_open && !app.files_open);
                        app.files_open = false;
                        ui.memory_mut(|m| m.close_popup());
                    }
                    let nf = app.room_file_count(i);
                    let files_word = if app.files_open { "Hide the files".to_string() } else if nf == 0 { "Files shared here".to_string() } else { format!("Files shared here ({nf})") };
                    if crate::shell::menu_item(ui, Icon::Paperclip, &files_word, CREAM()) {
                        app.files_open = !app.files_open;
                        ui.memory_mut(|m| m.close_popup());
                    }
                    if !archived {
                        let shift_word = match app.shift_in(app.channels[i].id) {
                            Some(s) => format!("Night shift, {} of {} done", s.count(crate::nightshift::TaskState::Done), s.tasks.len()),
                            None => "Plan a night shift".to_string(),
                        };
                        if crate::shell::menu_item(ui, Icon::Clock, &shift_word, CREAM()) {
                            crate::nightshift_ui::open(app, i);
                            ui.memory_mut(|m| m.close_popup());
                        }
                    }
                    if crate::shell::menu_item(ui, Icon::Picture, "Share as card", CREAM()) {
                        crate::card::open(crate::card::Source::Room(app.channels[i].id, None));
                        ui.memory_mut(|m| m.close_popup());
                    }
                    if crate::shell::menu_item(ui, Icon::Download, "Save this conversation...", CREAM()) {
                        ui.ctx().data_mut(|d| d.insert_temp(save_id, true));
                    }
                    if !archived && crate::shell::menu_item(ui, Icon::Archive, "Archive (history kept)", CREAM()) {
                        app.channels[i].archived = true;
                        app.say("Room archived; history kept");
                        ui.memory_mut(|m| m.close_popup());
                    }
                });
                if archived && action(ui, Icon::Restore, "Restore", LAUREL(), true).clicked() {
                    app.channels[i].archived = false;
                    app.say("Room restored with its history");
                }
                // one Members button, as in the house: who is here, who
                // answers, who goes first, and the way to change them
                crate::widgets::action_menu(ui, "Members", FOG(), |ui| {
                    ui.set_min_width(260.0);
                    if crate::shell::menu_item(ui, Icon::Quill, "Members, name and mission\u{2026}", CREAM()) {
                        app.open_edit_room(i);
                        ui.close_menu();
                    }
                    ui.separator();
                    let mut every = app.channels[i].everyone;
                    if ui
                        .radio_value(&mut every, true, "Everyone, in turn")
                        .on_hover_text("Each member answers your message in turn and reads what the others said first.")
                        .changed()
                        | ui.radio_value(&mut every, false, "Only the owner")
                            .on_hover_text("One agent answers. Pick which one below.")
                            .changed()
                    {
                        app.channels[i].everyone = every;
                        app.say(if every { "Everyone in the room answers now" } else { "Only the owner answers now" });
                    }
                    ui.label(RichText::new("An @mention always asks just that member.").color(DIM()).size(crate::theme::ts(11.0)));
                    ui.separator();
                    let everyone = app.channels[i].everyone;
                    ui.label(
                        RichText::new(if everyone { "Who answers first?" } else { "Who owns the current task?" })
                            .color(DIM())
                            .size(crate::theme::ts(11.0)),
                    );
                    let ms = members.clone();
                    for m in ms {
                        let name = app.agent_by_id(m).map(|a| a.name.clone()).unwrap_or_default();
                        let is = app.channels[i].owner == Some(m);
                        if ui
                            .selectable_label(
                                is,
                                RichText::new(format!("{}{}", name, if is { if everyone { "  (first)" } else { "  (owner)" } } else { "" }))
                                    .size(crate::theme::ts(11.5)),
                            )
                            .clicked()
                            && !is
                        {
                            app.channels[i].owner = Some(m);
                            app.seed_counter += 1;
                            let msg = crate::model::Message {
                                id: app.seed_counter,
                                speaker: Speaker::System,
                                who: app.app_name.clone(),
                                text: if everyone {
                                    format!("{name} answers first from now on.")
                                } else {
                                    format!("{name} now answers here. Mention someone else with @ to ask them.")
                                },
                                kind: MsgKind::Note,
                                time: app.now_label(),
                                delivered: true,
                                attachments: Vec::new(),
                            };
                            app.channels[i].messages.push(msg);
                            app.say("Task handed over");
                            ui.close_menu();
                        }
                    }
                });
                // Stop shows while answers are running, labelled, like an agent's
                let busy = app.channels[i].author_queue > 0;
                if !archived && busy && action(ui, Icon::Stop, "Stop", CORAL(), true).on_hover_text("Stop every answer in this room").clicked() {
                    let n = app.stop_room(i);
                    app.say(if n == 0 { "Nothing was running".to_string() } else { format!("Stopped {n} answer(s)") });
                }
                // remember how wide the buttons were, so the title can
                // take exactly the rest next frame at any text size
                // (only measured in one row: wrapped, the width says nothing)
                if !narrow {
                    let used = ui.max_rect().right() - ui.cursor().max.x;
                    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("room_header_buttons"), used));
                }
            };
            if narrow {
                ui.horizontal_wrapped(|ui| body(ui));
            } else {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| body(ui));
            }
        };
        ui.horizontal(|ui| {
            // the buttons on the right keep their room; the title and topic
            // are cut short with an ellipsis instead of running under them
            let title_w = if narrow { ui.available_width() } else { (ui.available_width() - buttons_w - 16.0).max(120.0) };
            ui.allocate_ui_with_layout(Vec2::new(title_w, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_max_width(title_w);
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add(egui::Label::new(RichText::new(&name).color(if archived { FOG() } else { CREAM() }).size(crate::theme::ts(24.0)).family(crate::theme::strong_family())).truncate());
                ui.add_space(2.0);
                ui.add(egui::Label::new(RichText::new(&topic).color(DIM()).size(crate::theme::ts(12.5))).truncate())
                    .on_hover_text(&topic);
            });
            if !narrow {
                buttons(ui);
            }
        });
        if narrow {
            ui.scope(|ui| {
                ui.set_max_width(ui.available_width());
                buttons(ui)
            });
        }

        // pages pinned to this room, one quiet line each
        let room_pin = crate::pages::Pin::Room(app.channels[i].id);
        if app.pages.iter().any(|p| p.pins.contains(&room_pin)) {
            ui.add_space(4.0);
            crate::pages_ui::pinned(ui, app, room_pin);
        }
        ui.add_space(6.0);
        // who answers is in the Who answers menu; here only what's happening
        let status: Option<String> = answering.as_ref().map(|who| format!("{who} is answering{}", if to_go > 0 { format!(", {to_go} still to go") } else { String::new() }));
        let spent = {
            let (c, t, n, _) = app.room_cost(app.channels[i].id);
            (n > 0).then(|| format!("{} so far \u{b7} {} tokens", crate::spend::money(c), crate::spend::short_tokens(t)))
        };
        // the spend sits beside the status when both fit, under it when not
        let both_fit = {
            let f = crate::theme::text_font(12.0);
            let wd = |t: &str| ui.painter().layout_no_wrap(t.to_string(), f.clone(), FOG()).size().x;
            status.as_deref().map(wd).unwrap_or(0.0) + spent.as_deref().map(wd).unwrap_or(0.0) + 48.0 <= ui.available_width()
        };
        ui.horizontal(|ui| {
            ui.set_max_width(ui.available_width());
            if let Some(t) = &status {
                if answering.is_some() {
                    ui.add(egui::Spinner::new().size(crate::theme::ts(11.0)).color(LAUREL()));
                }
                ui.add(egui::Label::new(RichText::new(t).color(if answering.is_some() { LAUREL() } else { FOG() }).size(crate::theme::ts(12.0))).truncate());
            }
            if let Some(c) = spent.as_ref().filter(|_| both_fit) {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(c).color(FOG()).size(crate::theme::ts(12.0)));
                });
            }
        });
        if let Some(c) = spent.as_ref().filter(|_| !both_fit) {
            ui.add(egui::Label::new(RichText::new(c).color(FOG()).size(crate::theme::ts(12.0))).truncate());
        }

        // discussions going on under notes, each with a way to stop it
        for (note, names, state) in app.discussions_in(i) {
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.set_max_width(ui.available_width());
                let r = ui.add(egui::Label::new(RichText::new(format!("{} are discussing #{note} \u{b7} {state}", crate::mail::names_list(&names))).color(IRIS()).size(crate::theme::ts(12.0))).truncate().sense(egui::Sense::click()));
                if r.on_hover_text("Open the note").clicked() {
                    app.board_open = true;
                    app.board_ui.reading = Some(note);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button(RichText::new("Stop").size(crate::theme::ts(11.5)).color(CORAL())).on_hover_text(format!("Stop the discussion of #{note}")).clicked() {
                        app.stop_discussion(i, note);
                    }
                });
            });
        }

        // the mission, one line; click it to change it
        let mission = app.channels[i].mission.clone();
        ui.add_space(2.0);
        if !mission.is_empty() { ui.horizontal(|ui| {
            ui.set_max_width(ui.available_width());
            let text = if mission.is_empty() {
                RichText::new("Add a mission: what this room works toward").color(FOG()).size(crate::theme::ts(12.0))
            } else {
                RichText::new(format!("Mission: {}", mission.replace('\n', " "))).color(CREAM()).size(crate::theme::ts(12.0))
            };
            let r = ui.add(egui::Label::new(text).truncate().sense(egui::Sense::click()));
            let r = if mission.is_empty() { r.on_hover_text("Every member reads the mission before answering.") } else { r.on_hover_text(&mission) };
            if r.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if r.clicked() {
                app.open_edit_room(i);
            }
        }); }
        ui.add_space(6.0);
        // where the room's header ends: the @ list never climbs over it
        let header_bottom = ui.cursor().top();
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("room_header_bottom"), header_bottom));
        let composer_key = egui::Id::new(("room_composer_h", app.channels[i].id));
        let composer_h = ui.ctx().data(|d| d.get_temp::<f32>(composer_key)).unwrap_or_else(|| 70.0 + crate::roomfiles::composer_extra(app, ui.available_width() - 28.0));
        // a jump to an old message (search, a note's source) lets go of the
        // bottom, or sticking to the newest line wins over the jump every frame
        let list = egui::ScrollArea::vertical().drag_to_scroll(false)
            .auto_shrink([false, false])
            .stick_to_bottom(app.board_ui.jump_to.is_none())
            .id_salt(("chan_scroll", i))
            .max_height(ui.available_height() - composer_h)
            .show(ui, |ui| { crate::widgets::follow_focus(ui);
                let room_members = crate::mention::members_of(app, i);
                // only the messages in sight are drawn; the rest keep their
                // measured height, so scrolling and the scroll bar stay true
                let mut lazy = crate::widgets::LazyRows::begin(ui, ("room_rows", app.channels[i].id));
                let count = app.channels[i].messages.len();
                for k in 0..count {
                    let (mid, size) = {
                        let m = &app.channels[i].messages[k];
                        (m.id, m.text.len() + m.attachments.len() * 100_000)
                    };
                    let keep = app.board_ui.jump_to == Some(mid);
                    lazy.row(ui, mid, size, keep, |ui| {
                    let m_owned = app.channels[i].messages[k].clone();
                    let m = &m_owned;
                    match m.kind {
        MsgKind::Lesson => crate::lessons_ui::row(ui, app, m),
        MsgKind::Changes => {
                            crate::changes_ui::card(ui, app, m);
                            ui.add_space(6.0);
                        }
        MsgKind::Note => {
                            ui.vertical(|ui| {
                                ui.set_max_width(ui.available_width() * 0.86);
                                egui::Frame::none()
                                    .inner_margin(egui::Margin::symmetric(10.0, 5.0))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(&m.text)
                                                .color(FOG())
                                                .size(crate::theme::ts(12.5)),
                                        );
                                    });
                            });
                            ui.add_space(3.0);
                        }
                        MsgKind::File => {
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(Vec2::splat(22.0), egui::Sense::hover());
                                tile_at(ui, r, Icon::Paperclip, LAUREL());
                                ui.label(RichText::new(format!("{} shared {}", m.who, m.text)).color(CREAM()).size(crate::theme::ts(11.5)));
                                ui.label(RichText::new(&m.time).color(DIM()).size(crate::theme::ts(11.0)));
                            });
                            ui.add_space(3.0);
                        }
                        MsgKind::Relay => relay_row(ui, ("room", i), m),
                        MsgKind::BrowserAsk => {
                            let cid = app.channels[i].id;
                            match app.room_ask(cid, m.id) {
                                Some((agent, card, _)) => {
                                    if let Some(am) = app.agent_by_id(agent).and_then(|a| a.messages.iter().find(|x| x.id == card)).cloned() {
                                        crate::shell::browser_ask_card(ui, app, agent, &am);
                                    }
                                }
                                None => {
                                    ui.label(RichText::new(&m.text).color(FOG()).size(crate::theme::ts(12.0)));
                                }
                            }
                        }
                        MsgKind::Reaction => {
                            ui.horizontal(|ui| {
                                ui.add_space(10.0);
                                chip(ui, Some(Icon::Check), &format!("{} reacted", m.who), IRIS());
                                ui.label(RichText::new(&m.text).color(FOG()).size(crate::theme::ts(11.0)));
                            });
                            ui.add_space(3.0);
                        }
                        _ => {
                            let jump_here = app.board_ui.jump_to == Some(m.id);
                            let row = ui.horizontal(|ui| {
                                let face = crate::theme::ts(14.0) * 2.5;
                                let (r, _) = ui.allocate_exact_size(Vec2::splat(face), egui::Sense::hover());
                                let agent = app.agents.iter().find(|a| a.name == m.who);
                                if let Some(a) = agent {
                                    crate::icons::draw_avatar(ui.painter(), r, a.seed, a.palette);
                                } else {
                                    crate::widgets::you_mark(ui.painter(), r.shrink(face * 0.12), &m.who);
                                }
                                let is_agent = agent.is_some();
                                // names in ink, in the serif: the face says who
                                let name_col = CREAM();
                                let _ = agent;
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(&m.who).color(name_col).size(crate::theme::ts(14.5)).family(crate::theme::strong_family()));
                                        // the time shows while the pointer or focus is on the
                                        // message (VoiceOver always reads it with the words)
                                        let near = ui.ctx().data(|d| d.get_temp::<bool>(egui::Id::new(("room_msg_near", m.id)))).unwrap_or(false);
                                        ui.label(RichText::new(&m.time).color(if near { DIM() } else { Color32::TRANSPARENT }).size(crate::theme::ts(11.0)));
                                    });
                                    // your own messages show their mentions as they were
                                    // highlighted while you typed them
                                    let mine = !is_agent && !crate::mention::find(&m.text, &room_members).is_empty();
                                    // the words themselves take the clicks: drag to select,
                                    // a web address opens, right-click for the menu
                                    // the words get ids of their own (by message), so no
                                    // other widget's id lands on them from frame to frame
                                    let shown = ui.push_id(("room_words", m.id), |ui| {
                                        if mine {
                                            let w = ui.available_width();
                                            let job = crate::mention::layout(&m.text, &room_members, crate::theme::text_font(13.5), CREAM(), w);
                                            ui.add(egui::Label::new(job).selectable(true).sense(egui::Sense::hover()))
                                        } else {
                                            let s = ui.scope(|ui| crate::widgets::markdown(ui, &m.text, 14.0, CREAM()));
                                            s.inner.unwrap_or(s.response)
                                        }
                                    }).inner;
                                    if !m.attachments.is_empty() {
                                        crate::roomfiles::cards(ui, &m.attachments, m.id);
                                    }
                                    let body = shown;
                                    crate::work::spot_pub(format!("msg-words:{}", m.id), body.rect);
                                    // what VoiceOver reads and Tab reaches: the whole message,
                                    // a stop that takes no clicks (the words keep those)
                                    let spoken = ui.interact(body.rect, egui::Id::new(("room_msg", i, m.id)), egui::Sense::focusable_noninteractive());
                                    crate::widgets::named(ui, &spoken, egui::WidgetType::Label, &format!("{} at {}: {}", m.who, m.time, crate::widgets::md_plain(&m.text)), None);
                                    let row = body.rect.expand2(Vec2::new(face + 16.0, 24.0));
                                    let near = spoken.has_focus() || ui.rect_contains_pointer(row);
                                    let key = egui::Id::new(("room_msg_near", m.id));
                                    if ui.ctx().data(|d| d.get_temp::<bool>(key)).unwrap_or(false) != near {
                                        ui.ctx().data_mut(|d| d.insert_temp(key, near));
                                        ui.ctx().request_repaint();
                                    }
                                    let pinned = app.channels[i].board.iter().any(|n| n.from_msg == Some(m.id));
                                    crate::widgets::words_menu(ui, &body, egui::Id::new(("room_msg_menu", i, m.id)), |ui| {
                                        if ui.add_enabled(!pinned, egui::Button::new(if pinned { "On the board" } else { "Pin to board" })).clicked() {
                                            match app.pin_message(i, m.id) {
                                                Ok(id) => {
                                                    app.board_open = true;
                                                    app.say(format!("Pinned to the board as #{id}"));
                                                }
                                                Err(e) => app.say(e),
                                            }
                                            ui.close_menu();
                                        }
                                        if ui.button("Copy text").clicked() {
                                            ui.ctx().copy_text(crate::widgets::md_plain(&m.text));
                                            ui.close_menu();
                                        }
                                        if ui.button("Copy as markdown").clicked() {
                                            ui.ctx().copy_text(m.text.clone());
                                            ui.close_menu();
                                        }
                                        if ui.button("Quote in reply").clicked() {
                                            crate::widgets::QUOTE.with(|q| *q.borrow_mut() = Some(crate::widgets::quoted(&m.text)));
                                            ui.close_menu();
                                        }
                                        if ui.button("Share as card").clicked() {
                                            crate::card::open(crate::card::Source::Room(app.channels[i].id, Some(m.id)));
                                            ui.close_menu();
                                        }
                                        let reading = crate::speech::reading() == Some(m.id);
                                        if ui.button(if reading { "Stop reading" } else { "Read aloud" }).clicked() {
                                            if reading { crate::speech::stop() } else { crate::speech::read(m.id, &m.text) }
                                            ui.close_menu();
                                        }
                                    });
                                });
                            });
                            // Copy and Quote in reply, at the row's top right while pointed at
                            let rr = egui::Rect::from_min_max(row.response.rect.min, egui::pos2(ui.max_rect().right() - 4.0, row.response.rect.bottom()));
                            match crate::widgets::hover_marks(ui, rr, ("room_msg_marks", m.id), &[(Icon::Copy, "Copy message"), (Icon::Quote, "Quote in reply")]) {
                                Some(0) => {
                                    let raw = ui.input(|i| i.modifiers.alt);
                                    crate::widgets::copy_noted(ui.ctx(), if raw { m.text.clone() } else { crate::widgets::md_plain(&m.text) }, rr.right_top());
                                }
                                Some(1) => crate::widgets::QUOTE.with(|q| *q.borrow_mut() = Some(crate::widgets::quoted(&m.text))),
                                _ => {}
                            }
                            // thumbs on a member's answer: what it learns from you starts here
                            // and thumbs and cost in one row under the words
                            let place = crate::lessons::Place::Room(app.channels[i].id);
                            let author = app.agents.iter().find(|a| a.name == m.who).map(|a| a.id).unwrap_or(0);
                            let left = rr.left() + crate::theme::ts(14.0) * 2.5 + ui.spacing().item_spacing.x;
                            crate::answer_bar::bar(ui, app, crate::answer_bar::Of::Room, place, author, m.id, rr, left);
                            crate::lessons_ui::why_panel(ui, app, place, m.id);
                            if jump_here {
                                // a note's source message, or a search hit:
                                // bring it into view and light it up
                                crate::palette::glow_found(ui, row.response.rect, m.id, &mut app.board_ui.jump_to);
                            }
                            ui.add_space(6.0);
                        }
                    }
                    });
                }
                lazy.end(ui);
                kickoff(ui, app, i);
                ui.add_space(4.0);
            });
        // scrolled, or kept at the bottom of more than fits (the offset may lag a frame)
        let scrolled = if list.content_size.y > list.inner_rect.height() + 1.0 { list.state.offset.y.max(1.0) } else { list.state.offset.y };
        crate::widgets::fade_top(ui, list.inner_rect, BG_PANEL(), scrolled);

        // composer for the room: one line that says who will answer. Its
        // height is measured each frame, so the messages above shrink to fit
        let composer_top = ui.cursor().min.y;
        egui::Frame::none().inner_margin(egui::Margin { left: 0.0, right: 0.0, top: 6.0, bottom: 2.0 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            crate::roomfiles::composer_files(ui, app);
            let waiting = app.channels[i].author_queue > 0;
            let hint = if everyone {
                "Message the room: everyone answers in turn, or @mention one"
            } else {
                "Message the room: the owner answers, or whoever you @mention"
            };
            let members = crate::mention::members_of(app, i);
            {
                // the buttons are measured first (last frame's width, laid
                // out again if it changed): the field gets what's left
                let id = egui::Id::new(("room_composer", app.channels[i].id));
                let gap = 10.0;
                let btn_key = id.with("buttons_w");
                let btn_w = ui.ctx().data(|d| d.get_temp::<f32>(btn_key)).unwrap_or(crate::theme::ts(13.0) * 4.0 + 120.0);
                let w = (ui.available_width() - btn_w - gap).max(120.0);
                // a pasted file path (Finder's Copy, then Cmd+V) attaches the file
                if ui.memory(|m| m.has_focus(id.with("edit"))) {
                    let pasted: Vec<std::path::PathBuf> = ui.input_mut(|inp| {
                        let mut got = Vec::new();
                        inp.events.retain(|e| {
                            if let egui::Event::Paste(t) = e {
                                let paths: Vec<std::path::PathBuf> = t
                                    .lines()
                                    .map(|l| l.trim().trim_start_matches("file://").to_string())
                                    .filter(|l| !l.is_empty())
                                    .map(std::path::PathBuf::from)
                                    .collect();
                                if !paths.is_empty() && paths.iter().all(|p| p.is_absolute() && p.exists()) {
                                    got.extend(paths);
                                    return false;
                                }
                            }
                            true
                        });
                        got
                    });
                    if !pasted.is_empty() {
                        crate::roomfiles::offer_all(app, pasted);
                    }
                }
                if FOCUS_COMPOSER.with(|f| f.replace(false)) {
                    // pictures of the list: focus the box, caret at the end
                    let edit_id = id.with("edit");
                    let mut st = egui::TextEdit::load_state(ui.ctx(), edit_id).unwrap_or_default();
                    let n = app.channel_composer.chars().count();
                    st.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(n))));
                    st.store(ui.ctx(), edit_id);
                    ui.memory_mut(|m| m.request_focus(edit_id));
                }
                let line_h = crate::widgets::field_line(ui, 12.5);
                let cmd = app.send_with_cmd;
                let (done, field) = crate::widgets::grow_field(ui, id.with("edit"), w, line_h, 8.0, |ui, tw| {
                    crate::mention::composer(ui, id, &mut app.channel_composer, &members, hint, tw, cmd)
                });
                let has = !app.channel_composer.trim().is_empty() || !app.room_pending.is_empty();
                let ok = has && app.channels[i].author_queue < crate::model::CHANNEL_QUEUE_LIMIT;
                // beside the field, on its bottom line, always in sight
                let bar = egui::Rect::from_min_max(egui::pos2(field.right() + gap, field.top()), egui::pos2(ui.max_rect().right(), field.bottom()));
                let mut bui = ui.new_child(egui::UiBuilder::new().max_rect(bar).layout(Layout::right_to_left(Align::Max)));
                {
                    let ui = &mut bui;
                    ui.spacing_mut().item_spacing.x = 6.0;
                    // Enter always tries, so a message that can't go says why
                    crate::work::spot_pub("composer-field".into(), field);
                    let send = send_button(ui, ok);
                    crate::work::spot_pub("composer-send".into(), send.rect);
                    if send.clicked() || (done.send && has) {
                        let text = app.channel_composer.clone();
                        let cid = app.channels[i].id;
                        let files = std::mem::take(&mut app.room_pending);
                        match app.send_to_room_files(i, &text, &files) {
                            Ok(()) => {
                                app.channel_composer.clear();
                                app.room_send_error = None;
                            }
                            Err(e) => {
                                app.room_pending = files;
                                app.room_send_error = Some((cid, e));
                            }
                        }
                    }
                    let clip = crate::icons::icon_button(ui, Icon::Paperclip, FOG(), 30.0, "Attach files, drop them on the room, or paste a screenshot");
                    crate::shell::dictate_button(ui, app, 30.0);
                    crate::work::spot_pub("room-paperclip".into(), clip.rect);
                    crate::work::spot_pub("composer-clip".into(), clip.rect);
                    if clip.clicked() {
                        if let Some(paths) = rfd::FileDialog::new().set_title("Share files in this room").pick_files() {
                            crate::roomfiles::offer_all(app, paths);
                        }
                    }
                }
                let used = bui.min_rect().width();
                if (used - btn_w).abs() > 0.5 {
                    ui.ctx().data_mut(|d| d.insert_temp(btn_key, used));
                    ui.ctx().request_discard("the room's send buttons were measured");
                }
            }
            // why the last message didn't go, under the box until the next try
            if let Some((cid, e)) = app.room_send_error.clone() {
                if cid == app.channels[i].id {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(format!("Not sent: {e}")).color(crate::theme::legible(crate::theme::CORAL())).size(crate::theme::ts(11.5)));
                        if !app.channels[i].round.is_empty() || app.room_jobs.values().any(|(c, _)| *c == cid) {
                            if crate::widgets::action(ui, Icon::Stop, "Stop the room", CORAL(), true).clicked() {
                                app.stop_room(i);
                                app.room_send_error = None;
                            }
                        }
                    });
                }
            }
            if waiting {
                ui.label(RichText::new("Waiting for an answer\u{2026}").color(DIM()).size(crate::theme::ts(11.0)));
            }
        });
        let used = ui.cursor().min.y - composer_top;
        if (used - composer_h).abs() > 0.5 {
            ui.ctx().data_mut(|d| d.insert_temp(composer_key, used));
            ui.ctx().request_discard("the room's message box changed height");
        }
    });
}

/// Send: the main action of the message box, in the primary colour.
/// Send: a round button with an arrow, filled when there's something to send.
pub fn send_button(ui: &mut egui::Ui, ok: bool) -> egui::Response {
    let (ink, fill) = if ok { (crate::theme::on_accent(), crate::theme::accent_bright()) } else { (FOG(), crate::theme::wash(if crate::theme::is_dark() { 16 } else { 12 })) };
    let d = SEND_D;
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(d), egui::Sense::click());
    let lift = if ok && resp.hovered() { 1.5 } else { 0.0 };
    ui.painter().circle_filled(r.center(), d / 2.0 + lift, fill);
    crate::icons::draw(ui.painter(), egui::Rect::from_center_size(r.center(), Vec2::splat(d * 0.46)), Icon::Send, ink, 1.0);
    crate::widgets::named(ui, &resp, egui::WidgetType::Button, "Send", None);
    if ok { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

/// The send button's width, for rows that leave it room.
pub const SEND_D: f32 = 38.0;

thread_local! {
    /// Set by `--view` pictures and tests: focus the room's message box, caret
    /// at the end, on the next frame.
    pub static FOCUS_COMPOSER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The new-room / edit-room sheet, over everything with the rest dimmed.
pub(crate) fn room_sheet(ctx: &egui::Context, app: &mut App) {
    if app.room_form.is_none() {
        return;
    }
    let real: Vec<(u64, String, u64, usize)> = app
        .agents
        .iter()
        .filter(|a| a.provider.is_real() && !a.archived)
        .map(|a| (a.id, a.name.clone(), a.seed, a.palette))
        .collect();
    let screen = ctx.screen_rect();
    // the dimming sits above the panels and under the sheet
    let layer = egui::LayerId::new(egui::Order::Middle, egui::Id::new("room_sheet_scrim"));
    ctx.layer_painter(layer).rect_filled(screen, 0.0, crate::theme::scrim());
    let mut save = false;
    let mut cancel = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let editing = app.room_form.as_ref().is_some_and(|f| f.editing.is_some());
    let w = 520.0_f32.min(screen.width() - 40.0);
    let max_h = screen.height() - 60.0;
    egui::Area::new(egui::Id::new("room_sheet")).sense(crate::widgets::BLOCK)
        .order(egui::Order::Foreground)
        .fixed_pos(egui::pos2(screen.center().x - w / 2.0, screen.top() + 30.0))
        .show(ctx, |ui| {
            crate::theme::float_frame()
                .inner_margin(egui::Margin::symmetric(28.0, 24.0))
                .show(ui, |ui| {
                    ui.set_width(w - 56.0);
                    egui::ScrollArea::vertical().drag_to_scroll(false)
                        .max_height(max_h - 40.0)
                        .min_scrolled_height(640.0_f32.min(max_h - 40.0))
                        .auto_shrink([false, true])
                        .show(ui, |ui| { crate::widgets::follow_focus(ui);
                        let f = app.room_form.as_mut().unwrap();
                        ui.spacing_mut().item_spacing.y = 6.0;
                        ui.label(RichText::new(if editing { "Edit room" } else { "New room" }).color(CREAM()).size(crate::theme::ts(28.0)).family(crate::theme::strong_family()));
                        ui.add_space(6.0);
                        let label = |ui: &mut egui::Ui, t: &str, hint: &str| {
                            ui.add_space(4.0);
                            ui.label(RichText::new(t).color(CREAM()).size(crate::theme::ts(13.5)));
                            if !hint.is_empty() {
                                ui.add(egui::Label::new(RichText::new(hint).color(FOG()).size(crate::theme::ts(12.0))).wrap());
                            }
                        };
                        label(ui, "Name", "");
                        let n = crate::widgets::add_named_text(ui, egui::TextEdit::singleline(&mut f.name).hint_text("The Workshop").desired_width(f32::INFINITY).font(crate::theme::text_font(14.0)), "Room name");
                        crate::widgets::named(ui, &n, egui::WidgetType::TextEdit, "Room name", None);
                        if !editing && f.name.is_empty() && f.members.is_empty() {
                            n.request_focus();
                        }
                        label(ui, "What it's for", "One line, shown under the name.");
                        let t = crate::widgets::add_named_text(ui, egui::TextEdit::singleline(&mut f.topic).hint_text("Our open room for ideas").desired_width(f32::INFINITY).font(crate::theme::text_font(14.0)), "What the room is for");
                        crate::widgets::named(ui, &t, egui::WidgetType::TextEdit, "What the room is for", None);
                        label(ui, "Mission", "What this group works toward, and how. Every agent reads it before it answers here.");
                        let m = crate::widgets::add_named_text(ui, 
                            egui::TextEdit::multiline(&mut f.mission)
                                .hint_text("Plan the spring fair: more stalls, a clear budget, a day people enjoy. Suggest freely, build on each other, back claims with sources.")
                                .desired_rows(4)
                                .desired_width(f32::INFINITY)
                                .font(crate::theme::text_font(14.0)), "Room mission");
                        crate::widgets::named(ui, &m, egui::WidgetType::TextEdit, "Room mission", None);
                        if let Some(rid) = f.editing {
                            ui.add_space(8.0);
                            crate::voice::picker(ui, &mut app.voice, crate::voice::For::Room(rid));
                        }
                        label(ui, "Members", "Tick who is in the room. The first one ticked answers first.");
                        if real.is_empty() {
                            ui.label(RichText::new("Make an agent on a real engine first.").color(CORAL()).size(crate::theme::ts(12.0)));
                        }
                        for (id, name, seed, pal) in &real {
                            let mut on = f.members.contains(id);
                            ui.horizontal(|ui| {
                                let c = ui.checkbox(&mut on, "");
                                crate::widgets::named(ui, &c, egui::WidgetType::Checkbox, &format!("{name} in the room"), Some(on));
                                let (r, _) = ui.allocate_exact_size(Vec2::splat(18.0), egui::Sense::hover());
                                crate::icons::draw_avatar(ui.painter(), r, *seed, *pal);
                                ui.label(RichText::new(name).color(CREAM()).size(crate::theme::ts(13.0)));
                                if f.members.first() == Some(id) && f.members.len() > 1 {
                                    ui.label(RichText::new("answers first").color(LAUREL()).size(crate::theme::ts(11.5)));
                                } else if on && f.members.len() > 1 && crate::widgets::quiet(ui, "make first").clicked() {
                                    f.members.retain(|m| m != id);
                                    f.members.insert(0, *id);
                                }
                                if c.changed() {
                                    if on {
                                        f.members.push(*id);
                                    } else {
                                        f.members.retain(|m| m != id);
                                    }
                                }
                            });
                        }
                        label(ui, "Who answers", "");
                        ui.radio_value(&mut f.owner_only, false, RichText::new("Everyone, in turn").size(crate::theme::ts(13.0)));
                        ui.radio_value(&mut f.owner_only, true, RichText::new("Only the first member").size(crate::theme::ts(13.0)));
                        label(ui, "Browser", "Which members may use their own web browser for this room's work. The others hand web work to them.");
                        ui.horizontal_wrapped(|ui| {
                            ui.radio_value(&mut f.browser, crate::browsing::RoomBrowser::Everyone, RichText::new("Everyone").size(crate::theme::ts(13.0)));
                            for id in f.members.clone() {
                                if let Some((_, name, _, _)) = real.iter().find(|r| r.0 == id) {
                                    ui.radio_value(&mut f.browser, crate::browsing::RoomBrowser::Member(id), RichText::new(name.as_str()).size(crate::theme::ts(13.0)));
                                }
                            }
                            ui.radio_value(&mut f.browser, crate::browsing::RoomBrowser::Nobody, RichText::new("Nobody").size(crate::theme::ts(13.0)));
                        });
                        if let crate::browsing::RoomBrowser::Member(m) = f.browser {
                            if !f.members.contains(&m) {
                                f.browser = crate::browsing::RoomBrowser::Everyone;
                            }
                        }
                        label(ui, "Memory", "On: what agents learn while working here is kept in the room, not in each agent's own memory, and every agent here reads the room's pinned facts.");
                        ui.checkbox(&mut f.keep_memory, RichText::new("Keep what agents learn here in this room").size(crate::theme::ts(13.0)));
                        label(ui, "Board talk", "Agents answer when a comment @mentions them, and can take turns discussing a note. Quiet hours: no agent wakes another, and discussions wait.");
                        let mut on = !f.talk.off;
                        if ui.checkbox(&mut on, RichText::new("Agents talk to each other on the board").size(crate::theme::ts(13.0))).changed() {
                            f.talk.off = !on;
                        }
                        ui.horizontal(|ui| {
                            let mut quiet = f.talk.quiet.is_some();
                            if ui.add_enabled(on, egui::Checkbox::new(&mut quiet, RichText::new("Quiet hours").size(crate::theme::ts(13.0)))).changed() {
                                f.talk.quiet = quiet.then_some((22, 7));
                            }
                            if let Some((a, b)) = f.talk.quiet.as_mut() {
                                ui.add_enabled(on, egui::DragValue::new(a).range(0..=23).custom_formatter(|v, _| format!("{:02}:00", v as u8)));
                                ui.label(RichText::new("to").color(FOG()).size(crate::theme::ts(12.5)));
                                ui.add_enabled(on, egui::DragValue::new(b).range(0..=23).custom_formatter(|v, _| format!("{:02}:00", v as u8)));
                            }
                        });
                        label(ui, "Second opinion", "Before a change by anyone here reaches you, another agent reads it. It can send the change back to be fixed once.");
                        let mut so = f.second_opinion.take();
                        let members = f.members.clone();
                        crate::secondop::editor(ui, app, &mut so, None, &members, "room");
                        let f = app.room_form.as_mut().unwrap();
                        f.second_opinion = so;
                        if let Some(e) = &f.error {
                            ui.add_space(4.0);
                            ui.label(RichText::new(e).color(CORAL()).size(crate::theme::ts(12.5)));
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            let ready = !f.name.trim().is_empty() && !f.members.is_empty();
                            if crate::creator::primary_button(ui, if editing { "Save changes" } else { "Create room" }, ready).clicked() {
                                save = true;
                            }
                            ui.add_space(6.0);
                            if quiet(ui, "Cancel").clicked() {
                                cancel = true;
                            }
                        });
                        if ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter)) {
                            save = true;
                        }
                        // The room's own memory, once the room exists.
                        let edit = app.room_form.as_ref().and_then(|f| f.editing);
                        if let Some(cid) = edit {
                            let has = app.channels.iter().any(|c| c.id == cid && (c.keep_memory || !c.memories.is_empty()));
                            if has {
                                ui.add_space(12.0);
                                ui.label(RichText::new("Room memory").color(CREAM()).size(crate::theme::ts(13.5)));
                                crate::shell::memory_list(ui, app, crate::memory::Owner::Room(cid), "Nothing kept in this room yet.");
                            }
                        }
                    });
                });
        });
    if save {
        match app.save_room_form() {
            Ok(_) => app.say(if editing { "Room updated" } else { "Room created" }),
            Err(e) => {
                if let Some(f) = app.room_form.as_mut() {
                    f.error = Some(e);
                }
            }
        }
    } else if cancel {
        app.room_form = None;
    }
}

/// A new room with nothing said yet: one click sends a warm-up that gets
/// every member working (the first room's own; a general one otherwise).
fn kickoff(ui: &mut egui::Ui, app: &mut App, i: usize) {
    let c = &app.channels[i];
    // gone once anything is said, or while you are typing your own
    if !c.messages.is_empty() || c.members.is_empty() || !app.channel_composer.trim().is_empty() {
        return;
    }
    let text = if c.name == format!("# {}", crate::creator::FIRST_ROOM) {
        crate::creator::KICKOFF.to_string()
    } else {
        "Say hello in one line each: who you are and what you'll take on here.".to_string()
    };
    ui.add_space(10.0);
    ui.label(egui::RichText::new("Get the room going").color(crate::theme::FOG()).size(crate::theme::ts(12.0)));
    ui.add_space(4.0);
    if crate::widgets::suggestion(ui, &text) {
        if let Err(e) = app.send_to_room(i, &text) {
            app.say(e);
        }
    }
}
