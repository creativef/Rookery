// Rookery — the outer shell: brand rail, agent list, and the content area.

use egui::{Align, Color32, Layout, Rect, RichText, Stroke, Vec2};

use crate::icons::{draw, Icon};
use crate::model::{App, ApprovalState, MsgPart, Permission, QueueState, SessionState, Speaker, Tab_};
use crate::theme::*;
use crate::widgets::*;

pub fn shell(ctx: &egui::Context, app: &mut App) {
    SHEET.with(|s| s.set(None));
    // "Quote in reply" from a message: into the box of the chat or room open now
    if let Some(q) = crate::widgets::QUOTE.with(|c| c.borrow_mut().take()) {
        if app.tab == Tab_::Channels {
            app.channel_composer = format!("{q}{}", app.channel_composer);
            crate::channels::FOCUS_COMPOSER.with(|f| f.set(true));
        } else if let Some(a) = app.agents.get_mut(app.selected) {
            a.draft = format!("{q}{}", a.draft);
        }
    }
    shell_inner(ctx, app);
    focus_ring(ctx);
    crate::widgets::copied_note(ctx);
    crate::roomfiles::forget_old_thumbs(ctx);
}

/// One amber ring around whatever has keyboard focus, for every control
/// alike (buttons, links, rows, text boxes), drawn on the control's own layer.
fn focus_ring(ctx: &egui::Context) {
    let Some(id) = ctx.memory(|m| m.focused()) else { return };
    let Some(r) = ctx.read_response(id) else { return };
    if !r.rect.is_positive() || ctx.data(|d| d.get_temp::<bool>(crate::widgets::own_ring_key(id)).unwrap_or(false)) {
        return;
    }
    // Tab moved it out of sight: the scroll area holding it follows next frame
    let key = egui::Id::new("rookery_follow_focus");
    if r.gained_focus() && r.interact_rect != r.rect {
        ctx.data_mut(|d| d.insert_temp(key, (r.layer_id, r.rect)));
        ctx.request_repaint();
    } else if r.interact_rect == r.rect {
        ctx.data_mut(|d| d.remove::<(egui::LayerId, egui::Rect)>(key));
    }
    let ring = r.rect.expand(2.0);
    ctx.layer_painter(r.layer_id).rect_stroke(ring, egui::Rounding::same(crate::theme::R_INNER + 2.0), egui::Stroke::new(2.0_f32, AMBER()));
}

fn shell_inner(ctx: &egui::Context, app: &mut App) {
    crate::palette::handle_shortcuts(ctx, app);
    crate::showme_ui::recording_bar(ctx, app);
    notes_bar(ctx, app);
    crate::home::ease_evening(ctx, app);
    crate::home::frame(ctx, app);

    // Floating pieces drawn on top of everything.
    delete_dialog(ctx, app);
    crate::palette::window(ctx, app);
    crate::card::sheet(ctx, app);
    crate::changes_ui::sheet(ctx, app);
    crate::showme_ui::setup(ctx, app);
    crate::showme_ui::sheet(ctx, app);
    if app.perch_picture {
        // the menu bar's small window, drawn where it would hang, for pictures
        let x = ctx.screen_rect().right() - crate::perch::PANEL_W - 140.0;
        // the picture is of the menu bar's window alone: the app behind is
        // covered, as the desktop would be
        egui::Area::new(egui::Id::new("perch_backdrop")).order(egui::Order::Foreground).interactable(false).fixed_pos(ctx.screen_rect().min).show(ctx, |ui| {
            ui.painter().rect_filled(ctx.screen_rect(), 0.0, crate::theme::BG_DEEP());
        });
        egui::Area::new(egui::Id::new("perch_picture")).sense(crate::widgets::BLOCK).order(egui::Order::Foreground).fixed_pos(egui::pos2(x, 6.0)).show(ctx, |ui| {
            crate::theme::float_frame().inner_margin(egui::Margin::same(14.0)).show(ui, |ui| {
                ui.set_width(crate::perch::PANEL_W - 28.0);
                let _ = crate::perch::panel(ui, app);
            });
        });
    }
    crate::notify::route_clicks(ctx, app);
    diagnostics(ctx, app);
    // the short notice ("Session resumed"), in the menu's empty stretch or
    // the scene's sky (home.rs says where), clear of any text
    if app.toast.is_some() {
        let screen = ctx.screen_rect();
        let slot = ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::new(crate::home::TOAST_SLOT)));
        let w = (screen.width() * 0.4).min(420.0);
        let foot = egui::Rect::from_min_size(egui::pos2(screen.right() - w - 24.0, screen.bottom() - 64.0), Vec2::new(w, 40.0));
        let first = match slot {
            Some(s) if s.width() >= 160.0 => egui::Rect::from_min_size(s.min, Vec2::new(s.width().min(420.0), s.height().clamp(32.0, 40.0))),
            _ => foot,
        };
        // a sheet or pop-up over the slot keeps the notice off it: the foot
        // instead, or, if that is covered too, the notice waits out of sight
        let covered = |r: egui::Rect| {
            ctx.memory(|m| {
                m.layer_ids().any(|l| {
                    l.order == egui::Order::Foreground && l.id != egui::Id::new("toast") && m.areas().is_visible(&l) && m.area_rect(l.id).is_some_and(|a| a.intersects(r))
                })
            })
        };
        let gap = [first, foot].into_iter().find(|r| !covered(*r));
        if let Some(gap) = gap {
        egui::Area::new(egui::Id::new("toast")).order(egui::Order::Tooltip).interactable(false).fixed_pos(gap.min).show(ctx, |ui| {
            ui.set_min_size(gap.size());
            toast_in(ui, app, gap);
        });
        }
    }
}

// ------------------------------------------------------------------ top bar


// ------------------------------------------------------------------ page rail




// ------------------------------------------------------------------ rail



/// What the right-click menu on an agent can do.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum AgentAction {
    Open,
    NewConvo,
    SideThread,
    Pin,
    Unread,
    Mute,
    Edit,
    Duplicate,
    Stop,
    Archive,
    Delete,
}

pub(crate) fn menu_item(ui: &mut egui::Ui, icon: Icon, text: &str, col: Color32) -> bool {
    let w = ui.painter().layout_no_wrap(text.to_string(), crate::theme::text_font(13.0), col).size().x + 48.0;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w.max(200.0), crate::theme::ts(13.0) + 16.0), egui::Sense::click());
    crate::widgets::named(ui, &resp, egui::WidgetType::Button, text, None);
    if resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(r, egui::Rounding::same(8.0), BG_CARD_HI());
    }
    let ir = Rect::from_min_size(egui::pos2(r.left() + 8.0, r.center().y - 6.5), Vec2::splat(13.0));
    draw(ui.painter(), ir, icon, col, 0.8);
    ui.painter().text(
        egui::pos2(ir.right() + 10.0, r.center().y),
        egui::Align2::LEFT_CENTER,
        text,
        crate::theme::text_font(13.0),
        col,
    );
    resp.clicked()
}

pub(crate) fn agent_menu(ui: &mut egui::Ui, a: &crate::model::Agent) -> Option<AgentAction> {
    ui.set_max_width(200.0);
    ui.spacing_mut().item_spacing.y = 2.0;
    ui.label(RichText::new(&a.name).color(DIM()).size(crate::theme::ts(11.0)).strong());
    let mut pick = None;
    let mut item = |ui: &mut egui::Ui, icon: Icon, text: &str, col: Color32, act: AgentAction| {
        if menu_item(ui, icon, text, col) {
            pick = Some(act);
        }
    };
    item(ui, Icon::Chevron, "Open", CREAM(), AgentAction::Open);
    item(ui, Icon::Plus, "New conversation", CREAM(), AgentAction::NewConvo);
    if !a.provider.is_real() {
        item(ui, Icon::Plus, "New side thread", CREAM(), AgentAction::SideThread);
    }
    ui.separator();
    item(ui, Icon::Dot, if a.pinned { "Unpin" } else { "Pin to top" }, CREAM(), AgentAction::Pin);
    item(ui, Icon::Dot, if a.unread > 0 { "Mark as read" } else { "Mark as unread" }, CREAM(), AgentAction::Unread);
    item(ui, Icon::Bell, if a.notify { "Mute notices" } else { "Unmute notices" }, CREAM(), AgentAction::Mute);
    ui.separator();
    item(ui, Icon::Quill, "Edit agent\u{2026}", CREAM(), AgentAction::Edit);
    item(ui, Icon::Plus, "Duplicate", CREAM(), AgentAction::Duplicate);
    if a.session == SessionState::Working {
        item(ui, Icon::Stop, "Stop work", AMBER(), AgentAction::Stop);
    }
    ui.separator();
    item(ui, if a.archived { Icon::Restore } else { Icon::Archive }, if a.archived { "Restore" } else { "Archive" }, CREAM(), AgentAction::Archive);
    item(ui, Icon::Cross, "Delete\u{2026}", CORAL(), AgentAction::Delete);
    pick
}

pub fn run_agent_action(app: &mut App, idx: usize, act: AgentAction) {
    match act {
        AgentAction::Open => {
            app.selected = idx;
            app.agents[idx].unread = 0;
        }
        AgentAction::NewConvo => {
            crate::home::step_in(app, idx);
            app.new_convo(idx);
        }
        AgentAction::SideThread => {
            app.selected = idx;
            app.start_side_thread(idx);
        }
        AgentAction::Pin => app.toggle_pin(idx),
        AgentAction::Unread => app.toggle_unread(idx),
        AgentAction::Mute => app.toggle_mute(idx),
        AgentAction::Edit => crate::creator::edit_agent(app, idx),
        AgentAction::Duplicate => app.duplicate_agent(idx),
        AgentAction::Stop => {
            app.selected = idx;
            app.stop_agent();
        }
        AgentAction::Archive => {
            let now = !app.agents[idx].archived;
            app.set_archived(idx, now);
        }
        AgentAction::Delete => app.confirm_delete = Some(app.agents[idx].id),
    }
}

/// The "delete for good?" question. Shown over everything until answered.
pub fn delete_dialog(ctx: &egui::Context, app: &mut App) {
    let Some(id) = app.confirm_delete else { return };
    let Some(idx) = app.agents.iter().position(|a| a.id == id) else {
        app.confirm_delete = None;
        return;
    };
    let name = app.agents[idx].name.clone();
    let last = app.agents.len() <= 1;
    let mut close = false;
    // dim everything behind the question
    egui::Area::new(egui::Id::new("delete_backdrop")).sense(crate::widgets::BLOCK)
        .order(egui::Order::Middle)
        .fixed_pos(egui::Pos2::ZERO)
        .show(ctx, |ui| {
            let screen = ctx.screen_rect();
            ui.allocate_rect(screen, crate::widgets::BLOCK);
            ui.painter().rect_filled(screen, 0.0, crate::theme::scrim());
        });
    // a plain card over the dimmed window: it is not a Tab stop itself
    egui::Area::new(egui::Id::new("delete_agent"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .sense(crate::widgets::BLOCK)
        .show(ctx, |ui| crate::theme::float_frame().show(ui, |ui| {
            ui.set_width(420.0);
            ui.label(RichText::new(format!("Delete {name}?")).color(CREAM()).size(crate::theme::ts(26.0)).family(crate::theme::strong_family()));
            ui.add_space(4.0);
            if last {
                ui.label(RichText::new("This is your only agent. Make another one first, or archive this one instead.").color(FOG()).size(crate::theme::ts(12.5)));
            } else {
                ui.label(
                    RichText::new("Its conversations and queue go too, and so do its browser (with any sites it was signed in to) and the logins you saved for it. This can't be undone. Files in its workspace folder are not touched.")
                        .color(FOG())
                        .size(crate::theme::ts(12.5)),
                );
            }
            ui.add_space(10.0);
            // one row when it fits, wrapping at large text sizes
            ui.horizontal_wrapped(|ui| {
                if !last && action(ui, Icon::Archive, "Archive instead", FOG(), true).clicked() {
                    app.set_archived(idx, true);
                    close = true;
                }
                if quiet(ui, "Cancel").clicked() {
                    close = true;
                }
                if !last && action(ui, Icon::Cross, "Delete for good", CORAL(), true).clicked() {
                    app.delete_agent(idx);
                    close = true;
                }
            });
        }));
    if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.confirm_delete = None;
    }
}

// ------------------------------------------------------------------ agents screen

thread_local! {
    /// Where the details sheet is, while it covers the chat (for the
    /// overlap tests: what's under it is hidden on purpose).
    pub static SHEET: std::cell::Cell<Option<egui::Rect>> = const { std::cell::Cell::new(None) };
}


/// The first open: a ready-made flock to start with in one click, whether
/// each engine is ready, and what a run will look like.
/// A new agent's empty chat: two first questions, sent with one click, so
/// the first answer is one step away (no typing, no blank page).
fn first_asks(ui: &mut egui::Ui, app: &mut App, idx: usize) {
    let a = &app.agents[idx];
    // only in an empty chat: under a conversation it's noise
    let asked = !a.messages.is_empty();
    if asked || !a.draft.trim().is_empty() || a.session == SessionState::Working || a.waiting() > 0 {
        return;
    }
    let asks = crate::creator::first_asks(app, idx);
    ui.add_space(10.0);
    ui.label(RichText::new("Try a first question").color(FOG()).size(crate::theme::ts(12.0)));
    ui.add_space(4.0);
    let mut send: Option<String> = None;
    ui.spacing_mut().item_spacing.y = 6.0;
    for q in &asks {
        if crate::widgets::suggestion(ui, q) {
            send = Some(q.clone());
        }
    }
    if let Some(q) = send {
        app.agents[idx].draft = q;
        app.send_composer();
    }
}

pub(crate) fn first_run(ui: &mut egui::Ui, app: &mut App) {
    use crate::engines::auth::{AuthState, EngineKind};
    let col_w = ui.available_width().min(780.0);
    ui.set_max_width(col_w);
    ui.add_space(8.0);
    ui.label(RichText::new("Your roost is empty").color(CREAM()).size(crate::theme::ts(24.0)).family(crate::theme::strong_family()).strong());
    ui.add_space(4.0);
    ui.label(
        RichText::new("An agent is Claude or Codex with a folder and a job of its own. Start with three ready-made ones, or make your own.")
            .color(FOG())
            .size(crate::theme::ts(13.0)),
    );
    ui.add_space(18.0);

    // ---- the flock
    let gap = 12.0;
    let card_w = ((col_w - gap * 2.0) / 3.0).floor();
    let mut make: Option<usize> = None;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (k, (name, shape, colour, job)) in crate::creator::FLOCK.iter().enumerate() {
            card_frame(BG_CARD()).show(ui, |ui| ui.vertical(|ui| {
                ui.set_width(card_w - 24.0);
                ui.set_min_height(150.0);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(52.0), egui::Sense::hover());
                    crate::faces::draw(ui.painter(), r, *shape, *colour, crate::faces::Pose::default());
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.add_space(6.0);
                        ui.label(RichText::new(*name).color(CREAM()).size(crate::theme::ts(15.0)).family(crate::theme::strong_family()).strong());
                        let kind = format!("a {} {}", crate::faces::COLORS[*colour].0.to_lowercase(), crate::faces::SHAPES[*shape].to_lowercase());
                        ui.label(RichText::new(kind).color(FOG()).size(crate::theme::ts(11.0)));
                    });
                });
                ui.add_space(8.0);
                ui.add(egui::Label::new(RichText::new(*job).color(CREAM()).size(crate::theme::ts(12.5))).wrap());
                ui.add_space(8.0);
                if crate::widgets::link(ui, &format!("Make only {name}")).clicked() {
                    make = Some(k);
                }
            }));
        }
    });
    if let Some(k) = make {
        crate::creator::make_starter(app, k);
    }
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        if crate::creator::primary_button(ui, "Make all three and start", true).clicked() {
            crate::creator::make_flock_and_room(app);
        }
        if crate::widgets::link(ui, "Make my own instead").clicked() {
            crate::creator::open_draft(app);
        }
    });
    ui.add_space(26.0);

    // ---- engines
    section_label(ui, "engines on this Mac");
    ui.add_space(4.0);
    for k in EngineKind::ALL {
        let state = app.auth_state(k);
        let (word, tint, ready) = match &state {
            AuthState::SignedIn(how) => (format!("ready, {how}"), LAUREL(), true),
            AuthState::Unknown | AuthState::Checking => ("checking...".to_string(), FOG(), true),
            AuthState::NotInstalled => ("not installed".to_string(), AMBER(), false),
            AuthState::SignedOut => ("not signed in".to_string(), AMBER(), false),
            AuthState::Failed(why) => (format!("couldn't check: {why}"), AMBER(), false),
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
            ui.painter().circle_filled(r.center(), 4.0, tint);
            ui.label(RichText::new(k.display()).color(CREAM()).size(crate::theme::ts(13.0)).strong());
            ui.label(RichText::new(word).color(FOG()).size(crate::theme::ts(12.5)));
            if !ready && crate::widgets::link(ui, if matches!(state, AuthState::NotInstalled) { "How to install" } else { "Sign in" }).clicked() {
                app.tab = Tab_::Settings;
                app.settings_section = 3;
            }
        });
    }
    ui.label(RichText::new("Agents can be made now; they run once an engine is ready.").color(FOG()).size(crate::theme::ts(11.5)));
    ui.add_space(22.0);

    // ---- what a run looks like (an example, drawn with the real parts)
    section_label(ui, "what a run looks like");
    ui.add_space(6.0);
    card_frame(BG_PANEL()).show(ui, |ui| {
        ui.set_width(col_w - 24.0);
        let (seed, colour) = (crate::creator::FLOCK[0].1 as u64, crate::creator::FLOCK[0].2);
        bubble(ui, Speaker::Me, "You", "", "Check the open pull request before I merge it.", AMBER(), None);
        bubble(ui, Speaker::Agent, "Quill", "", "Reading the diff now. Three files changed; I'll run the tests next.", crate::faces::color(colour), Some((seed, colour)));
        ui.add_space(4.0);
        egui::Frame::none()
            .fill(Color32::TRANSPARENT)
            .rounding(R_INNER)
            .inner_margin(egui::Margin::symmetric(10.0, 6.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(13.0), egui::Sense::hover());
                    draw(ui.painter(), r, Icon::Play, LAUREL(), 0.85);
                    ui.label(RichText::new("Now:").color(LAUREL()).size(crate::theme::ts(11.0)).strong());
                    ui.label(RichText::new("Running the tests").color(CREAM()).size(crate::theme::ts(11.0)));
                });
            });
        ui.add_space(6.0);
        needs_frame()
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                needs_title(ui, "Quill wants to run a command");
                ui.label(RichText::new("cargo test").color(FOG()).font(crate::theme::mono(12.0)));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    chip(ui, Some(Icon::Check), "Allow once", crate::theme::EMBER());
                    chip(ui, None, "Decline", FOG());
                });
            });
        ui.add_space(6.0);
        ui.label(
            RichText::new("An example. At Ask me first, every change and command waits for your Allow like this; you can stop a run at any time.")
                .color(FOG())
                .size(crate::theme::ts(11.5)),
        );
    });
}

/// An agent's text beside its room: its header, then the chat or About.
pub(crate) fn agent_text(ui: &mut egui::Ui, app: &mut App) {
    if app.agents.is_empty() {
        return;
    }
    chat_panel(ui, app);
}

/// Who this is: the face, the name, what it does and what it's on, and its
/// few controls.
fn house_header(ui: &mut egui::Ui, app: &mut App, idx: usize, waiting: bool) {
    let (name, seed, pal, role) = {
        let a = &app.agents[idx];
        (a.name.clone(), a.seed, a.palette, crate::widgets::md_plain(&a.role))
    };
    let job = crate::home::job_line(app, idx);
    // the way back to the whole house (Esc does the same)
    let back = ui.horizontal(|ui| {
        let back = ui.add(egui::Button::new(RichText::new("\u{2039}  Back to the house").color(FOG()).size(crate::theme::ts(13.0))).frame(false));
        // no room for the chat and the work together: one at a time, picked
        // on this line so it takes no height from either
        if let crate::workside::Layout::One(run) = crate::workside::layout(app, ui.ctx().screen_rect().width()) {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| crate::workside::switch(ui, app, run, waiting));
        }
        back
    }).inner;
    let back = back.on_hover_text("Esc");
    if back.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if back.clicked() {
        crate::home::back_to_house(app);
    }
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(64.0), egui::Sense::hover());
        crate::home::face(ui, r, seed, pal, app.agents[idx].session == SessionState::Paused);
        ui.add_space(6.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            catalog_buttons(ui, app, idx);
            ui.add_space(6.0);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                let h = ui.add(egui::Label::new(RichText::new(&name).color(CREAM()).size(crate::theme::ts(28.0)).family(crate::theme::strong_family())).truncate());
                crate::work::spot_pub("head-name".into(), h.rect);
                let sub = if role.trim().is_empty() { format!("{job}.") } else { format!("{}. {job}.", role.trim().trim_end_matches('.')) };
                let l = ui.add(egui::Label::new(RichText::new(&sub).color(FOG()).size(crate::theme::ts(15.5))).truncate());
                if l.hovered() {
                    l.on_hover_text(sub);
                }
            });
        });
    });
}

/// About: everything that was in the five Details tabs and the chips, in
/// one list.
fn about_page(ui: &mut egui::Ui, app: &mut App, idx: usize) {
    ui.add_space(10.0);
    egui::ScrollArea::vertical().drag_to_scroll(false).id_salt(("about", idx)).auto_shrink([false, false]).show(ui, |ui| {
        crate::widgets::follow_focus(ui);
        if crate::lessons_ui::ABOUT_FIRST.with(|f| f.get()) {
            about_section(ui, "What I've learned from you");
            crate::lessons_ui::about_list(ui, app, idx);
        }
        about_row(ui, "Who it is", |ui| {
            let a = &app.agents[idx];
            let kind = crate::faces::SHAPES[a.seed as usize % crate::faces::SHAPES.len()].to_lowercase();
            let colour = crate::faces::COLORS[a.palette % crate::faces::COLORS.len()].0.to_lowercase();
            ui.label(RichText::new(format!("A {colour} {kind}")).color(CREAM()).size(crate::theme::ts(15.5)));
            if crate::widgets::quiet(ui, "Edit").on_hover_text("Name, bird, colour, room, job, engine and limits").clicked() {
                crate::creator::edit_agent(app, idx);
            }
        });
        about_row(ui, "Thinks with", |ui| model_switch(ui, app, idx));
        about_row(ui, "Its room", |ui| {
            let cur = crate::home::place_of(app, idx);
            let c = egui::ComboBox::from_id_salt(("place", idx)).selected_text(crate::house::PLACES[cur].1).show_ui(ui, |ui| {
                for (k, p) in crate::house::PLACES.iter().enumerate() {
                    if ui.selectable_label(k == cur, p.1).clicked() {
                        app.agents[idx].place = Some(p.0.to_string());
                    }
                }
            });
            crate::widgets::name_only(ui, &c.response, "Its room in the house");
        });
        about_section(ui, "Conversations");
        crate::convos::about_list(ui, app, idx);
        about_section(ui, "This session");
        session_tab(ui, app, idx);
        if !app.agents[idx].provider.is_real() {
            about_section(ui, "Side threads");
            threads_pane(ui, app, idx);
        }
        about_section(ui, "Files");
        files_tab(ui, app, idx);
        about_section(ui, "Queue");
        queue_tab(ui, app, idx);
        about_section(ui, "Remembers");
        memory_tab(ui, app, idx);
        about_section(ui, "What I've learned from you");
        crate::lessons_ui::about_list(ui, app, idx);
        about_section(ui, "Keep or put away");
        let save_id = ui.make_persistent_id(("about_save", idx));
        let saving = ui.ctx().data(|d| d.get_temp::<bool>(save_id)).unwrap_or(false);
        ui.horizontal_wrapped(|ui| {
            if app.agents[idx].session == SessionState::Working && crate::home::pill(ui, "Pause after this step", BG_CARD_HI(), CREAM()).clicked() {
                app.agents[idx].session = SessionState::Paused;
                app.say("Session paused");
            }
            if crate::home::pill(ui, "Save this conversation", BG_CARD_HI(), CREAM()).clicked() {
                ui.ctx().data_mut(|d| d.insert_temp(save_id, !saving));
            }
            if crate::home::pill(ui, "Archive", BG_CARD_HI(), CREAM()).on_hover_text("Out of the house; its history is kept").clicked() {
                app.agents[idx].archived = true;
                app.say("Archived \u{2014} history kept, agent out of the list");
                let vis = app.visible_agents();
                app.selected = vis.first().copied().unwrap_or(0);
                app.house.about = false;
                app.house.in_agent = false;
            }
        });
        if saving && idx < app.agents.len() {
            ui.add_space(8.0);
            crate::export::panel(ui, app, crate::export::Target::Agent(idx));
        }
        ui.add_space(20.0);
    });
}

fn about_row(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    let r = ui.available_rect_before_wrap();
    ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0_f32, BG_CARD_HI()));
    ui.horizontal(|ui| {
        ui.set_min_height(64.0);
        let (lr, _) = ui.allocate_exact_size(Vec2::new(150.0, 24.0), egui::Sense::hover());
        ui.painter().text(lr.left_center(), egui::Align2::LEFT_CENTER, label, crate::theme::text_font(15.5), FOG());
        add(ui);
    });
}

fn about_section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(18.0);
    ui.label(RichText::new(title).color(CREAM()).size(crate::theme::ts(20.0)).family(crate::theme::strong_family()));
    ui.add_space(6.0);
}

fn chat_panel(ui: &mut egui::Ui, app: &mut App) {
    let idx = app.selected.min(app.agents.len().saturating_sub(1));
    // files dragged from Finder onto the chat attach to the next message
    let drop_name = app.agents.get(idx).map(|a| a.name.clone()).unwrap_or_default();
    crate::roomfiles::agent_drops(ui.ctx(), app, ui.max_rect(), &drop_name);
    let (name, tint) = {
        let a = &app.agents[idx];
        (a.name.clone(), a.tint())
    };

    ui.vertical(|ui| {
        // what waits on the person, oldest first
        let waiting: Vec<u64> = app.agents[idx].messages.iter().filter(|m| app.need_of_msg(idx, m)).map(|m| m.id).collect();
        house_header(ui, app, idx, !waiting.is_empty());
        if app.house.about {
            about_page(ui, app, idx);
            return;
        }
        crate::convos::bar(ui, app, idx);
        ui.add_space(8.0);

        // what waits sits just above the message box, never scrolled away
        // or under the list's edge, one at a time
        let pick_key = egui::Id::new(("pinned_ask", app.agents[idx].id));
        if let Some(j) = app.board_ui.jump_to.filter(|j| waiting.contains(j)) {
            // a search, a notice or Work asked for this one
            ui.data_mut(|d| d.insert_temp(pick_key, j));
            app.board_ui.jump_to = None;
        }
        let pinned = ui.data(|d| d.get_temp::<u64>(pick_key)).filter(|p| waiting.contains(p)).or(waiting.first().copied());

        if let crate::workside::Layout::One(run) = crate::workside::layout(app, ui.ctx().screen_rect().width()) {
            if app.house.side.work_up {
                let id = app.agents[idx].id;
                crate::changes_ui::side(ui, app, id, run);
                return;
            }
        }
        let room = ui.available_height();
        let box_key = egui::Id::new(("message_box_h", idx));
        // one too tall to fit above the box stays at the end of the chat,
        // where its answers are in view and the rest is a scroll up
        let ask_most = room - ui.data(|d| d.get_temp::<f32>(box_key)).unwrap_or(132.0) - 24.0;
        let ask_key = ask_height(ui, pinned.unwrap_or(0));
        let tall = pinned.is_some() && ui.data(|d| d.get_temp::<f32>(ask_key)).unwrap_or(0.0) > ask_most;
        // kept for each request on its own, so moving one to or from the
        // chat never lays the page out with the other's height
        let held = pinned.filter(|_| !tall);
        let composer_key = egui::Id::new(("composer_h", idx, held));
        let composer_h = ui.data(|d| {
            let get = |k| d.get_temp::<f32>(k);
            get(composer_key).unwrap_or(get(box_key).unwrap_or(132.0) + held.and_then(|_| get(ask_key)).unwrap_or(0.0) + 20.0)
        });
        let list = egui::ScrollArea::vertical().drag_to_scroll(false)
            .auto_shrink([false, false])
            .stick_to_bottom(app.board_ui.jump_to.is_none())
            .id_salt(("chat_scroll", app.agents[idx].id, app.agents[idx].convo))
            .max_height((ui.available_height() - composer_h).max(0.0))
            // (else it keeps 64 points, and pushes the message box off a short window)
            .min_scrolled_height(0.0)
            .show(ui, |ui| { crate::widgets::follow_focus(ui);
                ui.add_space(4.0);
                // only the messages in sight are drawn (see LazyRows)
                let mut lazy = crate::widgets::LazyRows::begin(ui, ("chat_rows", app.agents[idx].id, app.agents[idx].convo));
                let count = app.agents[idx].messages.len();
                for k in 0..count {
                    let (mid, size) = {
                        let m = &app.agents[idx].messages[k];
                        (m.id, m.text.len() + m.attachments.len() * 100_000 + app.agents[idx].reactions.get(&m.id).map_or(0, |r| r.len()) * 10_000_000)
                    };
                    if waiting.contains(&mid) {
                        continue;
                    }
                    let jump_here = app.board_ui.jump_to == Some(mid);
                    lazy.row(ui, mid, size, jump_here, |ui| {
                    let row_top = ui.cursor().top();
                    let m_owned = app.agents[idx].messages[k].clone();
                    let m = &m_owned;
                    if k == 0 || app.agents[idx].messages[k - 1].time != m.time {
                        ui.add_space(2.0);
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new(&m.time).color(DIM()).size(crate::theme::ts(11.0)));
                        });
                    }
                    match m.kind {
                        crate::model::MsgKind::Compacted => {
                            compact_marker(ui, &m.text, tint);
                            return;
                        }
                        crate::model::MsgKind::File => {
                            file_bubble(ui, &m.who, &m.text, &m.time, tint);
                        }
                        crate::model::MsgKind::ToolCall => tool_card(ui, app, idx, m),
                        crate::model::MsgKind::Approval => approval_card(ui, app, idx, m),
                        crate::model::MsgKind::Question => question_card(ui, app, idx, m),
                        crate::model::MsgKind::Code => code_block(ui, m),
                        crate::model::MsgKind::Relay => relay_row(ui, ("chat", idx), m),
                        crate::model::MsgKind::Memory => memory_row(ui, app, idx, m),
                        crate::model::MsgKind::Lesson => crate::lessons_ui::row(ui, app, m),
                        crate::model::MsgKind::Changes => crate::changes_ui::card(ui, app, m),
                        crate::model::MsgKind::BrowserAsk => {
                            let agent = app.agents[idx].id;
                            browser_ask_card(ui, app, agent, m);
                        }
                        crate::model::MsgKind::Limit => crate::cap::limit_card(ui, app, idx, m),
                        crate::model::MsgKind::Stuck => crate::stuck::stuck_card(ui, app, idx, m),
                        _ => {
                            // Files ride with the message, listed under its text.
                            let mut body = m.text.clone();
                            if !m.attachments.is_empty() {
                                if !body.trim().is_empty() {
                                    body.push('\n');
                                }
                                let total: u64 = m.attachments.iter().map(|a| a.bytes).sum();
                                for f in &m.attachments {
                                    body.push_str(&format!(
                                        "\u{25b8} {}  \u{b7}  {}\n",
                                        f.name,
                                        f.size_label()
                                    ));
                                }
                                body.push_str(&format!(
                                    "{} file{}  \u{b7}  {}",
                                    m.attachments.len(),
                                    if m.attachments.len() == 1 { "" } else { "s" },
                                    crate::model::human_bytes(total)
                                ));
                            }
                            let face = match m.speaker {
                                Speaker::Agent | Speaker::Peer => app.agents.iter().find(|a| a.name == m.who).map(|a| (a.seed, a.palette)),
                                _ => None,
                            };
                            let tint = match m.speaker {
                                Speaker::Peer => app.agents.iter().find(|a| a.name == m.who).map(|a| crate::faces::color(a.palette)).unwrap_or(tint),
                                _ => tint,
                            };
                            bubble(ui, m.speaker, &m.who, "", &body, tint, face);
                        }
                    }
                    reaction_row(ui, app, idx, m.id);
                    if m.speaker == Speaker::Agent && m.kind == crate::model::MsgKind::Text {
                        // thumbs: what it learns from you starts here
                        let place = crate::lessons::Place::Agent(app.agents[idx].id);
                        // thumbs, check, skill and cost: one row under the words
                        let r = Rect::from_x_y_ranges(ui.max_rect().left()..=ui.max_rect().right() - 4.0, row_top..=ui.cursor().top());
                        let left = ui.max_rect().left() + crate::theme::ts(14.0) * 2.6 + 8.0 + 2.0;
                        crate::answer_bar::bar(ui, app, crate::answer_bar::Of::Chat(idx), place, app.agents[idx].id, m.id, r, left);
                        crate::lessons_ui::why_panel(ui, app, place, m.id);
                    }
                    ui.add_space(3.0);
                    if jump_here {
                        // found by search: bring it into view and light it up
                        let r = Rect::from_x_y_ranges(ui.max_rect().x_range(), row_top..=ui.cursor().top());
                        crate::palette::glow_found(ui, r, m.id, &mut app.board_ui.jump_to);
                    }
                    });
                }
                lazy.end(ui);
                if app.agents[idx].messages.is_empty() && !app.agents[idx].convos.is_empty() {
                    crate::convos::fresh_note(ui, app, idx);
                } else {
                    first_asks(ui, app, idx);
                }
                if let Some(mid) = pinned.filter(|_| tall) {
                    waiting_card(ui, app, idx, &waiting, mid, ask_key, ask_most);
                }
                if app.agents[idx].session == SessionState::Working {
                    typing(ui, &name, tint, app.calm_now());
                }
                ui.add_space(8.0);
            });
        // scrolled, or kept at the bottom of more than fits (the offset may lag a frame)
        let scrolled = if list.content_size.y > list.inner_rect.height() + 1.0 { list.state.offset.y.max(1.0) } else { list.state.offset.y };
        crate::widgets::fade_top(ui, list.inner_rect, BG_PANEL(), scrolled);

        // What's under the messages (the running strip, the composer and
        // its files) is measured each frame, so it never runs off the card.
        let top = ui.cursor().min.y;
        ui.add_space(4.0);
        if let Some(mid) = held {
            waiting_card(ui, app, idx, &waiting, mid, ask_key, ask_most);
        }
        let box_top = ui.cursor().min.y;
        let tight = pinned.is_some() && room < crate::theme::ts(14.0) / 16.0 * 340.0;
        composer(ui, app, idx, tight);
        let box_h = ui.cursor().min.y - box_top;
        ui.data_mut(|d| d.insert_temp(box_key, box_h));
        let used = ui.cursor().min.y - top;
        if (used - composer_h).abs() > 0.5 {
            ui.ctx().data_mut(|d| d.insert_temp(composer_key, used));
            // Lay this frame out again with the right height before it's
            // shown, so the messages never jump while the pane is resized.
            ui.ctx().request_discard("the composer changed height");
        }
    });
}

/// Where a request's height is kept, for this width and text size.
fn ask_height(ui: &egui::Ui, mid: u64) -> egui::Id {
    egui::Id::new(("ask_height", mid, ui.max_rect().width().round() as i32, crate::theme::ts(14.0) as i32))
}

/// One request waiting on the person, with how many wait and a way to the
/// next. Its height is kept: over `most`, it belongs in the chat.
fn waiting_card(ui: &mut egui::Ui, app: &mut App, idx: usize, waiting: &[u64], mid: u64, key: egui::Id, most: f32) {
    let Some(m) = app.agents[idx].messages.iter().find(|m| m.id == mid).cloned() else { return };
    let shown = ui.scope(|ui| {
        if waiting.len() > 1 {
            let at = waiting.iter().position(|w| *w == mid).unwrap_or(0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{} of {} waiting for you", at + 1, waiting.len())).color(FOG()).size(crate::theme::ts(12.0)));
                if crate::widgets::quiet(ui, "Next").clicked() {
                    let pick = egui::Id::new(("pinned_ask", app.agents[idx].id));
                    ui.data_mut(|d| d.insert_temp(pick, waiting[(at + 1) % waiting.len()]));
                }
            });
            ui.add_space(2.0);
        }
        match m.kind {
            crate::model::MsgKind::Question => question_card(ui, app, idx, &m),
            crate::model::MsgKind::BrowserAsk => {
                let agent = app.agents[idx].id;
                browser_ask_card(ui, app, agent, &m);
            }
            crate::model::MsgKind::Limit => crate::cap::limit_card(ui, app, idx, &m),
            crate::model::MsgKind::Stuck => crate::stuck::stuck_card(ui, app, idx, &m),
            _ => approval_card(ui, app, idx, &m),
        }
        ui.add_space(6.0);
    });
    let h = shown.response.rect.height();
    let was = ui.data(|d| d.get_temp::<f32>(key));
    // the tallest it has been: a card can lay out a little taller in one
    // place than the other, and must not move back and forth over it
    if was.is_none_or(|w| h > w + 0.5) {
        ui.data_mut(|d| d.insert_temp(key, h));
        if (was.unwrap_or(0.0) > most) != (h > most) {
            ui.ctx().request_discard("a request moved between the chat and the box");
        }
    }
}

/// The agent's provider and model, always in view. Click to change the
/// model; the next message uses it.
fn model_switch(ui: &mut egui::Ui, app: &mut App, idx: usize) {
    let (p, ep) = (app.agents[idx].provider, app.agents[idx].endpoint);
    let tint = app.agents[idx].tint();
    let label = format!("{}  \u{00b7}  {}", app.provider_name(p, ep), app.model_label(p, &app.agents[idx].model));
    let galley = ui.painter().layout_no_wrap(label.clone(), crate::theme::text_font(12.5), CREAM());
    let (r, resp) = ui.allocate_exact_size(galley.size() + Vec2::new(48.0, 12.0), egui::Sense::click());
    let fill = if resp.hovered() { BG_CARD_HI() } else { crate::theme::wash(if crate::theme::is_dark() { 16 } else { 12 }) };
    ui.painter().rect_filled(r, egui::Rounding::same(R_INNER), fill);
    draw(ui.painter(), Rect::from_center_size(egui::pos2(r.left() + 14.0, r.center().y), Vec2::splat(13.0)), p.icon(), crate::theme::ink(tint), 0.85);
    ui.painter().galley(egui::pos2(r.left() + 26.0, r.center().y - galley.size().y / 2.0), galley, CREAM());
    let c = egui::pos2(r.right() - 13.0, r.center().y);
    ui.painter().add(egui::Shape::line(vec![egui::pos2(c.x - 3.5, c.y - 1.5), egui::pos2(c.x, c.y + 2.0), egui::pos2(c.x + 3.5, c.y - 1.5)], Stroke::new(1.4_f32, FOG())));
    crate::widgets::named(ui, &resp, egui::WidgetType::Button, &format!("Model: {label}. Change"), None);
    let pop = ui.make_persistent_id(("model_switch", idx));
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(pop));
    }
    let resp = resp.on_hover_text("Change the model. The next message uses it.");
    egui::popup_below_widget(ui, pop, &resp, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
        ui.set_min_width(320.0);
        ui.label(RichText::new(format!("{} models", app.provider_name(p, ep))).color(FOG()).size(crate::theme::ts(12.0)));
        ui.add_space(4.0);
        let mut m = app.agents[idx].model.clone();
        let changed = match app.models_for(p, ep) {
            crate::catalog::Listing::Ready(list) => crate::creator::model_list(ui, app, &list, &mut m),
            crate::catalog::Listing::Loading => {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(crate::theme::ts(14.0)));
                    ui.label(RichText::new("Asking for its models...").color(FOG()).size(crate::theme::ts(12.5)));
                });
                false
            }
            crate::catalog::Listing::Failed(why) => {
                ui.label(RichText::new(why).color(AMBER()).size(crate::theme::ts(12.5)));
                let before = m.clone();
                crate::widgets::add_named_text(ui, egui::TextEdit::singleline(&mut m).hint_text("type a model id"), "Model id");
                m != before && ui.input(|i| i.key_pressed(egui::Key::Enter))
            }
        };
        if changed {
            app.agents[idx].model = crate::model::pick_model(p, &m);
            app.say(format!("{} now uses {}", app.agents[idx].name, app.model_label(p, &app.agents[idx].model)));
            ui.memory_mut(|m| m.close_popup());
        }
    });
}

/// The chat header's actions: one labelled Stop (or Resume), the details
/// pane, and everything else in a "…" menu. Drawn right to left.
fn catalog_buttons(ui: &mut egui::Ui, app: &mut App, idx: usize) {
    let session = app.agents[idx].session;

    // the agent's About page: everything about it, in one place
    let about = app.house.about;
    if crate::home::button(ui, if about { "Back to chat" } else { "About" }, false).clicked() {
        app.house.about = !about;
    }

    // the one control that must always be easy to find
    match session {
        SessionState::Working => {
            let b = crate::widgets::action(ui, Icon::Stop, "Stop", CORAL(), true)
                .on_hover_text("Stop now; the job goes back to the front of the queue");
            if b.clicked() {
                app.stop_agent();
            }
        }
        SessionState::Paused | SessionState::Stopped => {
            let b = crate::widgets::action(ui, Icon::Play, "Resume", LAUREL(), true).on_hover_text("Carry on with the queue");
            if b.clicked() {
                app.resume_agent();
            }
        }
        SessionState::Ready => {}
    }
}

fn compact_marker(ui: &mut egui::Ui, text: &str, tint: Color32) {
    ui.add_space(2.0);
    egui::Frame::none()
        .inner_margin(egui::Margin::symmetric(2.0, 6.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
                draw(ui.painter(), r, Icon::Gauge, IRIS(), 0.85);
                ui.label(RichText::new("Context compacted").color(IRIS()).size(crate::theme::ts(11.0)).strong());
                let _ = tint;
            });
            ui.label(RichText::new(text).color(FOG()).size(crate::theme::ts(11.5)));
        });
    ui.add_space(3.0);
}

fn file_bubble(ui: &mut egui::Ui, who: &str, name: &str, time: &str, tint: Color32) {
    egui::Frame::none()
        .fill(BG_CARD())
        .rounding(R_CARD)
        .stroke(Stroke::new(1.0_f32, BG_LINE()))
        .inner_margin(egui::Margin::symmetric(12.0, 9.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (r, _) = ui.allocate_exact_size(Vec2::splat(28.0), egui::Sense::hover());
                tile_at(ui, r, Icon::Paperclip, tint);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(RichText::new(name).color(CREAM()).size(crate::theme::ts(12.5)));
                    ui.label(
                        RichText::new(format!("{who} \u{00b7} delivered {time} \u{00b7} click to open"))
                            .color(DIM())
                            .size(crate::theme::ts(11.0)),
                    );
                });
            });
        });
}

fn tool_card(ui: &mut egui::Ui, app: &App, idx: usize, m: &crate::model::Message) {
    let (label, detail, ok, ms) = match app.agents[idx].parts.get(&m.id) {
        Some(MsgPart::Tool(t)) => (t.label.clone(), t.detail.clone(), t.ok, t.ms),
        _ => (m.text.clone(), String::new(), true, 0),
    };
    egui::Frame::none()
        .fill(BG_PANEL())
        .rounding(egui::Rounding::same(R_INNER))
        .stroke(Stroke::new(0.7_f32, BG_LINE()))
        .inner_margin(egui::Margin::symmetric(10.0, 8.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(20.0), egui::Sense::hover());
                tile_at(
                    ui,
                    r,
                    if ok { Icon::Check } else { Icon::Stop },
                    if ok { LAUREL() } else { CORAL() },
                );
                // the result at the right first; the step's words take
                // what's left, cut with "…" (the full words on hover)
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ms > 0 {
                        ui.label(RichText::new(format!("{ms} ms")).color(DIM()).size(crate::theme::ts(11.0)));
                    }
                    chip(
                        ui,
                        None,
                        if ok { "ok" } else { "failed" },
                        if ok { LAUREL() } else { CORAL() },
                    );
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(egui::Label::new(RichText::new(&label).color(CREAM()).size(crate::theme::ts(11.5)).strong()).truncate()).on_hover_text(&label);
                    });
                });
            });
            if !detail.is_empty() {
                ui.add_space(2.0);
                egui::Frame::none()
                    .fill(BG_DEEP())
                    .rounding(egui::Rounding::same(R_INNER))
                    .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(&detail).monospace().color(FOG()).size(crate::theme::ts(11.0)));
                    });
            }
        });
}

fn code_block(ui: &mut egui::Ui, m: &crate::model::Message) {
    let shown = egui::Frame::none()
        .fill(BG_DEEP())
        .rounding(egui::Rounding::same(R_INNER))
        .stroke(Stroke::new(0.7_f32, BG_LINE()))
        .inner_margin(egui::Margin::symmetric(10.0, 8.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                chip(ui, Some(Icon::Quill), "code", IRIS());
                ui.label(RichText::new(&m.who).color(DIM()).size(crate::theme::ts(11.0)));
            });
            ui.add_space(2.0);
            ui.add(egui::Label::new(RichText::new(&m.text).monospace().color(CREAM()).size(crate::theme::ts(11.0))).selectable(true).sense(egui::Sense::hover()));
        });
    // the code's own Copy, at its top right
    let r = shown.response.rect.shrink(4.0);
    if crate::widgets::hover_marks(ui, r, ("code", m.id), &[(Icon::Copy, "Copy code")]) == Some(0) {
        crate::widgets::copy_noted(ui.ctx(), m.text.clone(), r.right_top());
    }
}

fn approval_card(ui: &mut egui::Ui, app: &mut App, idx: usize, m: &crate::model::Message) {
    let (action_text, detail, state) = match app.agents[idx].parts.get(&m.id) {
        Some(MsgPart::Approval(ap)) => (ap.action.clone(), ap.detail.clone(), ap.state),
        _ => (m.text.clone(), String::new(), ApprovalState::Pending),
    };
    let pending = state == ApprovalState::Pending;
    let frame = if pending { needs_frame() } else { egui::Frame::none().inner_margin(egui::Margin::symmetric(2.0, 6.0)) };
    frame
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if pending {
                needs_title(ui, "Needs your approval");
            } else {
                ui.label(RichText::new("Approval").color(FOG()).size(crate::theme::ts(14.0)).family(crate::theme::strong_family()));
            }
            ui.label(RichText::new(&action_text).color(CREAM()).size(crate::theme::ts(14.0)));
            if !detail.is_empty() {
                // a long command scrolls, so the answers stay in sight
                let tall = if pending { (ui.ctx().screen_rect().height() * 0.22).clamp(90.0, 260.0) } else { f32::INFINITY };
                egui::ScrollArea::vertical().id_salt(("approval-detail", m.id)).max_height(tall).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(&detail).color(DIM()).size(crate::theme::ts(11.0))).wrap());
                });
            }
            ui.add_space(4.0);
            match state {
                ApprovalState::Pending => {
                    ui.horizontal(|ui| {
                        if ember_action(ui, Icon::Check, "Allow once").clicked() {
                            app.answer_approval(idx, m.id, true);
                        }
                        if action(ui, Icon::Cross, "Decline", CREAM(), true).clicked() {
                            app.answer_approval(idx, m.id, false);
                        }
                    });
                }
                ApprovalState::Allowed => {
                    chip(ui, Some(Icon::Check), "Allowed", LAUREL());
                }
                ApprovalState::Denied => {
                    chip(ui, Some(Icon::Cross), "Denied", CORAL());
                }
            }
        });
}

/// The browser waits for the person: a sign-in, a new site, code to run.
/// Shown in the agent's chat and, for a room's run, in the room.
pub(crate) fn browser_ask_card(ui: &mut egui::Ui, app: &mut App, agent: u64, m: &crate::model::Message) {
    use crate::browsing::{AskKind, Choice};
    let ask = app.agent_by_id(agent).and_then(|a| match a.parts.get(&m.id) {
        Some(MsgPart::BrowserAsk(b)) => Some(b.clone()),
        _ => None,
    });
    let Some(ask) = ask else { return };
    let tint = crate::theme::EMBER();
    let frame = if ask.outcome.is_none() { needs_frame() } else { egui::Frame::none().inner_margin(egui::Margin::symmetric(2.0, 6.0)) };
    frame
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(18.0), egui::Sense::hover());
                tile_at(ui, r, Icon::Viewfinder, tint);
                // the title wraps in the room the time leaves it
                let time_w = ui.fonts(|f| f.layout_no_wrap(m.time.clone(), egui::FontId::proportional(crate::theme::ts(10.5)), DIM()).size().x) + 12.0;
                ui.allocate_ui(Vec2::new((ui.available_width() - time_w).max(80.0), 0.0), |ui| {
                    ui.add(egui::Label::new(RichText::new(&m.text).color(CREAM()).size(crate::theme::ts(14.0)).strong()).wrap());
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(&m.time).color(DIM()).size(crate::theme::ts(10.5)));
                });
            });
            let line = match ask.kind {
                AskKind::SignIn => {
                    let why = if ask.detail.is_empty() { String::new() } else { format!("{}. ", ask.detail.trim_end_matches('.')) };
                    format!("{why}Sign in yourself in its browser window, then press I'm signed in. It waits up to 15 minutes; it never sees what you type.")
                }
                AskKind::Site if ask.detail.starts_with("It read") => format!("{}. Opening a new site could carry what it read out of Rookery.", ask.detail),
                AskKind::Site if ask.detail.starts_with("A click") => format!("{} {} isn't on its list of sites yet.", ask.detail, ask.site),
                AskKind::Site => format!("{} isn't on its list of sites yet. It works at Ask first, so it waits for you.", ask.detail),
                AskKind::Code => format!("It works at Ask first. The code: {}", ask.detail),
                AskKind::Human => "A captcha or \u{201c}verify you're human\u{201d} page. Agents never try to solve these: deal with it yourself in its browser window, then hand it back. It waits up to 15 minutes.".to_string(),
                AskKind::Tool => match crate::browsing::tool_card(&ask.detail).2.as_str() {
                    "must" => format!("Through {}. Sending, deleting and changing events always wait for you, whatever the agent's mode. This is exactly what would go:", ask.site),
                    "after" => format!("Through {}. It read mail, events or files in this run, so changes through another add-on wait for you: they could carry that out.", ask.site),
                    _ => format!("A connector tool, through {}. It works at Ask first, so it waits for you.", ask.site),
                },
                AskKind::Step => ask.detail.clone(),
            };
            ui.add(egui::Label::new(RichText::new(line).color(FOG()).size(crate::theme::ts(11.5))).wrap());
            let (_, _, why, full) = crate::browsing::tool_card(&ask.detail);
            if ask.kind == AskKind::Tool && why == "must" && !full.is_empty() {
                ui.add_space(4.0);
                egui::Frame::none().fill(BG_CARD_HI()).rounding(8.0).inner_margin(egui::Margin::symmetric(10.0, 8.0)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    // who it goes to and the subject are never scrolled out
                    // of sight; only a long body scrolls
                    let (head, body) = match full.split_once("\n\n") {
                        Some((h, b)) if h.lines().all(|l| l.contains(": ")) => (h, b),
                        _ => ("", full.as_str()),
                    };
                    if !head.is_empty() {
                        ui.add(egui::Label::new(RichText::new(head).color(CREAM()).size(crate::theme::ts(12.0)).strong()).wrap().selectable(true));
                        if !body.trim().is_empty() {
                            ui.add_space(6.0);
                        }
                    }
                    if !body.trim().is_empty() {
                        // on a short window the body takes less room, so the card's
                        // header and buttons still fit together
                        let tall = (ui.ctx().screen_rect().height() * 0.22).clamp(90.0, 260.0);
                        egui::ScrollArea::vertical().id_salt(("tool-card", m.id)).max_height(tall).show(ui, |ui| {
                            ui.add(egui::Label::new(RichText::new(body).color(CREAM()).size(crate::theme::ts(12.0))).wrap().selectable(true));
                        });
                    }
                });
            }
            if ask.kind == AskKind::Tool && why == "must" && ask.outcome.is_none() {
                // next to the buttons, how many addresses it goes to, so a
                // list longer than the window can't hide anyone
                let n: usize = full.split("\n\n").next().unwrap_or("").lines()
                    .filter_map(|l| ["To: ", "Cc: ", "Bcc: "].iter().find_map(|p| l.strip_prefix(p)))
                    .map(|v| v.split(',').filter(|x| !x.trim().is_empty()).count())
                    .sum();
                if n > 1 {
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(RichText::new(format!("Goes to {n} addresses.")).color(CREAM()).size(crate::theme::ts(12.0)).strong()).wrap());
                }
            }
            ui.add_space(4.0);
            match &ask.outcome {
                None => {
                    ui.horizontal_wrapped(|ui| {
                        let mut pick = None;
                        match ask.kind {
                            AskKind::SignIn => {
                                if action(ui, Icon::Viewfinder, "Show the browser window", IRIS(), true).clicked() {
                                    app.show_browser_window(agent);
                                }
                                if ember_action(ui, Icon::Check, "I'm signed in").clicked() {
                                    pick = Some(Choice::SignedIn);
                                }
                                if quiet(ui, "Skip").clicked() {
                                    pick = Some(Choice::Skip);
                                }
                            }
                            AskKind::Site => {
                                if ember_action(ui, Icon::Check, "Allow once").on_hover_text("For the rest of this run").clicked() {
                                    pick = Some(Choice::AllowOnce);
                                }
                                if action(ui, Icon::Check, "Always for this site", LAUREL(), true).clicked() {
                                    pick = Some(Choice::Always);
                                }
                                if action(ui, Icon::Cross, "Decline", CORAL(), true).clicked() {
                                    pick = Some(Choice::Decline);
                                }
                            }
                            AskKind::Tool => {
                                if ember_action(ui, Icon::Check, "Allow once").clicked() {
                                    pick = Some(Choice::AllowOnce);
                                }
                                if crate::browsing::tool_card(&ask.detail).2 != "must" && action(ui, Icon::Check, "Always for this tool", LAUREL(), true).clicked() {
                                    pick = Some(Choice::Always);
                                }
                                if action(ui, Icon::Cross, "Decline", CORAL(), true).clicked() {
                                    pick = Some(Choice::Decline);
                                }
                            }
                            AskKind::Human => {
                                if action(ui, Icon::Viewfinder, "Show its browser", IRIS(), true).clicked() {
                                    app.show_browser_window(agent);
                                }
                                if ember_action(ui, Icon::Check, "Done, hand it back").clicked() {
                                    pick = Some(Choice::SignedIn);
                                }
                                if quiet(ui, "Leave it").on_hover_text("It won't open that site again in this run").clicked() {
                                    pick = Some(Choice::Decline);
                                }
                            }
                            AskKind::Step => {
                                if action(ui, Icon::Viewfinder, "Show its browser", IRIS(), true).clicked() {
                                    app.show_browser_window(agent);
                                }
                                if ember_action(ui, Icon::Check, "Do this step").clicked() {
                                    pick = Some(Choice::AllowOnce);
                                }
                                if action(ui, Icon::Cross, "Stop here", CORAL(), true).clicked() {
                                    pick = Some(Choice::Decline);
                                }
                            }
                            AskKind::Code => {
                                if ember_action(ui, Icon::Check, "Allow once").clicked() {
                                    pick = Some(Choice::AllowOnce);
                                }
                                if action(ui, Icon::Cross, "Decline", CORAL(), true).clicked() {
                                    pick = Some(Choice::Decline);
                                }
                            }
                        }
                        if let Some(c) = pick {
                            app.answer_browser_ask(agent, m.id, c);
                        }
                    });
                }
                Some(done) => {
                    chip(ui, None, done, FOG());
                }
            }
        });
    ui.add_space(4.0);
}

/// An agent's browser: the sites it opens without asking (at "Ask first")
/// and the logins it can type without seeing them.
fn browser_settings(ui: &mut egui::Ui, app: &mut App, idx: usize) {
    let agent_id = app.agents[idx].id;
    let small = |t: &str| RichText::new(t.to_string()).color(DIM()).size(crate::theme::ts(11.0));
    if app.agents[idx].permission == crate::model::Permission::Ask {
        ui.add_space(4.0);
        ui.label(RichText::new("Sites it opens without asking").color(FOG()).size(crate::theme::ts(11.5)));
        let sites = app.agents[idx].browser_sites.clone();
        if sites.is_empty() {
            ui.label(small("None yet: every new site waits for your OK in the chat."));
        }
        let mut drop = None;
        ui.horizontal_wrapped(|ui| {
            for s in &sites {
                let c = chip(ui, None, &format!("{s}  \u{00d7}"), FOG()).rect;
                let c = ui.interact(c, ui.id().with(("site_chip", s)), egui::Sense::click());
                crate::widgets::named(ui, &c, egui::WidgetType::Button, &format!("Remove {s} from the list"), None);
                if c.on_hover_text("Remove from the list").clicked() {
                    drop = Some(s.clone());
                }
            }
        });
        if let Some(d) = drop {
            app.agents[idx].browser_sites.retain(|x| *x != d);
        }
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 70.0).max(80.0);
            crate::widgets::add_named_text(ui, egui::TextEdit::singleline(&mut app.site_input).desired_width(w).hint_text("Add a site, like example.com"), "Add a site");
            if quiet(ui, "Add").clicked() && !app.site_input.trim().is_empty() {
                let site = app.site_input.clone();
                match app.add_browser_site(agent_id, &site) {
                    Ok(()) => app.site_input.clear(),
                    Err(e) => app.say(e),
                }
            }
        });
    }
    ui.add_space(4.0);
    ui.label(RichText::new("Saved logins").color(FOG()).size(crate::theme::ts(11.5)));
    ui.label(small("Kept in the macOS Keychain. The agent only learns the name: it types the name and its browser types the value."));
    let names = app.agents[idx].browser_logins.clone();
    for n in &names {
        ui.horizontal(|ui| {
            ui.label(RichText::new(n).color(CREAM()).size(crate::theme::ts(11.5)).monospace());
            ui.label(small("\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if crate::icons::icon_button(ui, Icon::Cross, CORAL(), 18.0, "Delete this login").clicked() {
                    app.remove_browser_login(agent_id, n);
                }
            });
        });
    }
    ui.horizontal(|ui| {
        let w = ((ui.available_width() - 70.0) / 2.0).max(60.0);
        crate::widgets::add_named_text(ui, egui::TextEdit::singleline(&mut app.login_input.0).desired_width(w).hint_text("SHOP_PASSWORD"), "Login name");
        crate::widgets::add_named_text(ui, egui::TextEdit::singleline(&mut app.login_input.1).desired_width(w).password(true).hint_text("value"), "Login value");
        if quiet(ui, "Save").clicked() {
            let (n, v) = app.login_input.clone();
            match app.add_browser_login(agent_id, &n, &v) {
                Ok(name) => {
                    app.login_input = Default::default();
                    app.say(format!("Saved {name} for its browser"));
                }
                Err(e) => app.say(e),
            }
        }
    });
}

fn question_card(ui: &mut egui::Ui, app: &mut App, idx: usize, m: &crate::model::Message) {
    let (prompt, options, chosen) = match app.agents[idx].parts.get(&m.id) {
        Some(MsgPart::Question(q)) => (q.prompt.clone(), q.options.clone(), q.chosen),
        _ => (m.text.clone(), Vec::new(), None),
    };
    let frame = if chosen.is_none() { needs_frame() } else { egui::Frame::none().inner_margin(egui::Margin::symmetric(2.0, 6.0)) };
    frame
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if chosen.is_none() {
                needs_title(ui, "A question for you");
            } else {
                ui.label(RichText::new("A question for you").color(FOG()).size(crate::theme::ts(14.0)).family(crate::theme::strong_family()));
            }
            ui.add(egui::Label::new(RichText::new(&prompt).color(CREAM()).size(crate::theme::ts(14.0))).wrap());
            ui.add_space(3.0);
            // the answers side by side, as on Work; the chosen one ticked
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                for (i, opt) in options.iter().enumerate() {
                    let on = chosen == Some(i);
                    let picked = if chosen.is_none() { action(ui, Icon::Send, opt, CREAM(), true).clicked() } else { chip_click(ui, on.then_some(Icon::Check), opt, CREAM(), on) };
                    if picked {
                        if let Some(MsgPart::Question(q)) = app.agents[idx].parts.get_mut(&m.id) {
                            q.chosen = Some(i);
                        }
                        app.say(format!("Chose: {opt}"));
                    }
                }
            });
            if let Some(i) = chosen {
                if let Some(opt) = options.get(i) {
                    ui.add_space(2.0);
                    ui.label(RichText::new(format!("Answered: {opt}")).color(DIM()).size(crate::theme::ts(11.0)));
                }
            }
        });
}

/// The microphone by the message box: the Mac's own dictation.
pub(crate) fn dictate_button(ui: &mut egui::Ui, app: &mut App, size: f32) {
    let tip = "Dictate: click in the message box, then press Fn twice (or the microphone key). The Mac turns speech into text.";
    let b = crate::icons::icon_button(ui, Icon::Mic, FOG(), size, tip);
    crate::work::spot_pub("composer-mic".into(), b.rect);
    if b.clicked() && !crate::macmenu::start_dictation() {
        app.say("Click in the message box and press Fn twice to dictate. Turn it on in System Settings > Keyboard > Dictation.");
    }
}

/// The newest answer to something you asked, once the agent is done: its
/// actions stay in view and it can be read aloud or kept as a card.
pub(crate) fn is_newest_answer(app: &App, idx: usize, msg: u64) -> bool {
    let a = &app.agents[idx];
    if a.session == SessionState::Working {
        return false;
    }
    let Some(last) = a.messages.last() else { return false };
    last.id == msg && last.speaker == Speaker::Agent && matches!(last.kind, crate::model::MsgKind::Text) && a.messages.iter().any(|m| m.speaker == Speaker::Me)
}

fn reaction_row(ui: &mut egui::Ui, app: &mut App, idx: usize, id: u64) {
    let reactions = match app.agents[idx].reactions.get(&id) {
        Some(r) if !r.is_empty() => r.clone(),
        _ => return,
    };
    ui.horizontal(|ui| {
        // under the words, where the answer's actions start too
        ui.add_space(crate::theme::ts(14.0) * 2.6 + 10.0 - ui.spacing().item_spacing.x);
        ui.spacing_mut().item_spacing.x = 4.0;
        for (ri, r) in reactions.iter().enumerate() {
            if chip_click(ui, None, &format!("{} {}", r.label, r.count), FOG(), false) {
                if let Some(list) = app.agents[idx].reactions.get_mut(&id) {
                    if let Some(x) = list.get_mut(ri) {
                        x.count += 1;
                    }
                }
            }
        }
    });
}

fn typing(ui: &mut egui::Ui, name: &str, tint: Color32, calm: bool) {
    ui.horizontal(|ui| {
        ui.add_space(4.0);
        let t = ui.input(|i| i.time) as f32;
        for i in 0..3 {
            let phase = if calm {
                0.55
            } else {
                (t * 3.0 - i as f32 * 0.5).sin() * 0.5 + 0.5
            };
            let r = 2.4 + phase * 1.2;
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
            ui.painter()
                .circle_filled(rect.center(), r, tint.gamma_multiply(0.5 + phase * 0.5));
        }
        ui.label(RichText::new(format!("{name} is working")).color(DIM()).size(crate::theme::ts(11.0)));
    });
}

fn composer(ui: &mut egui::Ui, app: &mut App, idx: usize, tight: bool) {
    let (running, session, waiting) = {
        let a = &app.agents[idx];
        (a.running_item().map(|q| q.text.clone()), a.session, a.waiting())
    };

    if let Some(running_text) = &running {
        // (the job is in the header too, so a short window can spare this row)
        if session == SessionState::Working && !tight {
            running_strip(ui, running_text, waiting, app);
        }
    }
    crate::limits::wait_row(ui, app, idx);
    // a held queue with nothing running: say so, with the way to let it go
    if app.agents[idx].queue_paused && session != SessionState::Working && waiting > 0 {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{waiting} waiting, held")).color(FOG()).size(crate::theme::ts(14.0)));
            if crate::widgets::quiet(ui, "Let them run").clicked() {
                app.agents[idx].queue_paused = false;
                app.say("Queue running");
            }
        });
        ui.add_space(4.0);
    }

    egui::Frame::none()
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // Files waiting to go with this message, each with a way to drop
            // it.
            if !app.pending.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                    let mut drop_at: Option<usize> = None;
                    let row_start = ui.max_rect().left();
                    for (i, f) in app.pending.iter().enumerate() {
                        // A chip goes to the next line when it won't fit (its
                        // width is known from the frame before); a frame's
                        // content can't tell the row to wrap on its own.
                        let key = egui::Id::new(("pending_chip", i, &f.name));
                        let known = ui.ctx().data(|d| d.get_temp::<f32>(key));
                        if let Some(w) = known {
                            // (in a wrapping row, available_width is the whole row)
                            if ui.cursor().min.x > row_start + 1.0 && ui.max_rect().right() - ui.cursor().min.x < w {
                                ui.end_row();
                            }
                        }
                        let chip = card_frame_stroked(BG_CARD(), BG_LINE()).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                let (ir, _) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
                                draw(ui.painter(), ir, Icon::Paperclip, FOG(), 0.85);
                                ui.add(egui::Label::new(RichText::new(&f.name).color(CREAM()).size(crate::theme::ts(11.0))).truncate())
                                    .on_hover_text(format!("{} \u{b7} {}", f.mark(), f.size_label()));
                                if crate::icons::icon_button(ui, Icon::Cross, DIM(), 14.0, "Remove")
                                    .clicked()
                                {
                                    drop_at = Some(i);
                                }
                            });
                        });
                        let w = chip.response.rect.width();
                        if known.map_or(true, |k| (k - w).abs() > 0.5) {
                            ui.ctx().data_mut(|d| d.insert_temp(key, w));
                            ui.ctx().request_discard("a file chip was measured");
                        }
                    }
                    if let Some(i) = drop_at {
                        app.detach(i);
                    }
                });
                ui.add_space(2.0);
            }

            // rare words, only when they change what Send does
            {
                let a = &app.agents[idx];
                let tip = !a.draft.trim().is_empty() && crate::model::would_tip_over(a, &a.draft);
                let near = app.pending.len() + 2 >= crate::model::MAX_ATTACHMENTS;
                if tip || near {
                    ui.horizontal_wrapped(|ui| {
                        if tip {
                            chip(ui, Some(Icon::Gauge), "will summarise first", AMBER());
                        }
                        if near {
                            chip(ui, Some(Icon::Paperclip), &format!("{} of {} files \u{b7} {}", app.pending.len(), crate::model::MAX_ATTACHMENTS, crate::model::human_bytes(app.pending_bytes())), LAUREL());
                        }
                    });
                    ui.add_space(2.0);
                }
            }

            // one row: the message box, then the microphone, the clip and Send
            let hint = format!("Message {}", app.agents[idx].name);
            let edit_id = egui::Id::new(("agent_composer", app.agents[idx].id));
            let line_h = crate::widgets::field_line(ui, 14.0);
            let tools = 30.0 * 2.0 + crate::channels::SEND_D + 6.0 * 3.0 + 2.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let full = (ui.available_width() - tools).max(120.0);
                let (r, field) = crate::widgets::grow_field(ui, edit_id, full, line_h, 8.0, |ui, tw| {
                    ui.add(
                        egui::TextEdit::multiline(&mut app.agents[idx].draft)
                            .id(edit_id)
                            .desired_rows(1)
                            .desired_width(tw)
                            .frame(false)
                            .hint_text(hint)
                            .font(crate::theme::text_font(14.0)),
                    )
                });
                crate::widgets::name_text(ui, &r, &format!("Message {}", app.agents[idx].name));
                crate::work::spot_pub("composer-field".into(), field);
                // Enter sends and Shift+Enter makes a new line, or (Settings >
                // General) Cmd+Enter sends and Enter makes a new line.
                let cmd_mode = app.send_with_cmd;
                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter) && if cmd_mode { i.modifiers.command } else { !i.modifiers.shift });
                if enter && r.has_focus() {
                    app.send_composer();
                }
                ui.with_layout(Layout::left_to_right(Align::Max), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    dictate_button(ui, app, 30.0);
                let b = crate::icons::icon_button(ui, Icon::Paperclip, FOG(), 30.0, "Attach a file or image");
                crate::work::spot_pub("composer-clip".into(), b.rect);
                if b.clicked() {
                    // Pick a real file.
                    let picked = rfd::FileDialog::new()
                        .set_title("Attach a file or image")
                        .pick_file()
                        .and_then(|p| {
                            let meta = std::fs::metadata(&p).ok()?;
                            let name = p.file_name()?.to_string_lossy().to_string();
                            let mut a = crate::model::Attachment::new(name, meta.len());
                            a.path = Some(p.to_string_lossy().to_string());
                            Some(a)
                        });
                    match picked {
                        Some(file) => match app.attach(file) {
                            Ok(()) => {
                                app.say(format!(
                                    "{} attached ({})",
                                    app.pending.last().map(|a| a.name.clone()).unwrap_or_default(),
                                    app.pending
                                        .last()
                                        .map(|a| a.size_label())
                                        .unwrap_or_default()
                                ));
                            }
                            Err(e) => app.say(e.message()),
                        },
                        None => {}
                    }
                }
                    let empty = app.agents[idx].draft.trim().is_empty();
                    let b = crate::channels::send_button(ui, !empty);
                    let b = if app.agents[idx].session == SessionState::Working && !empty { b.on_hover_text("Goes in the queue, after what it's doing now") } else { b };
                    crate::work::spot_pub("composer-send".into(), b.rect);
                    if b.clicked() && !empty {
                        app.send_composer();
                    }
                });
            });
        });
}

fn running_strip(ui: &mut egui::Ui, text: &str, waiting: usize, app: &mut App) {
    egui::Frame::none()
        .fill(Color32::TRANSPARENT)
        .rounding(R_INNER)
        .inner_margin(egui::Margin::symmetric(10.0, 6.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(13.0), egui::Sense::hover());
                draw(ui.painter(), r, Icon::Play, LAUREL(), 0.85);
                // the count and the stop button keep their room on the right;
                // the job's text takes what's left, cut short with "…"
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let held = app.agents.get(app.selected).map_or(false, |a| a.queue_paused);
                    if held {
                        let b = crate::icons::icon_button(ui, Icon::Play, LAUREL(), 22.0, "Let the queue run again");
                        if b.clicked() {
                            if let Some(a) = app.agents.get_mut(app.selected) {
                                a.queue_paused = false;
                            }
                            app.say("Queue running");
                        }
                    } else if waiting > 0 {
                        let b = crate::icons::icon_button(ui, Icon::Pause, FOG(), 22.0, "Hold the queue after this job");
                        if b.clicked() {
                            if let Some(a) = app.agents.get_mut(app.selected) {
                                a.queue_paused = true;
                            }
                            app.say("Queue paused");
                        }
                    }
                    if waiting > 0 {
                        ui.label(RichText::new(format!("+{waiting} waiting")).color(DIM()).size(crate::theme::ts(11.0)));
                    }
                    let b = crate::icons::icon_button(ui, Icon::Stop, CORAL(), 22.0, "Stop and put this job back at the front");
                    if b.clicked() {
                        app.stop_agent();
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(egui::Label::new(RichText::new(crate::truncate(text, 200)).color(CREAM()).size(crate::theme::ts(11.0))).truncate());
                    });
                });
            });
        });
    ui.add_space(4.0);
}

// ------------------------------------------------------------------ session panel


fn session_tab(ui: &mut egui::Ui, app: &mut App, idx: usize) {
    let (provider, model, tint, workspace, reasoning, context_used, window, compacted, auto, turns, session) = {
        let a = &app.agents[idx];
        (
            a.provider,
            a.model.clone(),
            a.tint(),
            a.workspace.clone(),
            a.reasoning.label(),
            a.context_used,
            a.window(),
            a.compacted,
            a.auto_compact,
            a.turns,
            a.session,
        )
    };

    section_label(ui, "engine");
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(28.0), egui::Sense::hover());
        tile_at(ui, r, provider.icon(), tint);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let ep = app.agents[idx].endpoint;
            ui.label(RichText::new(app.provider_name(provider, ep)).color(CREAM()).size(crate::theme::ts(12.5)).strong());
            ui.label(RichText::new(app.model_label(provider, &model)).color(DIM()).size(crate::theme::ts(11.0)));
        });
    });
    kv_row(ui, "Reasoning", reasoning, FOG());
    // What this agent may do on its own: three levels.
    let mut perm = app.agents[idx].permission;
    let before = perm;
    ui.horizontal(|ui| {
        { let combo_shown = egui::ComboBox::from_id_salt(("perm", idx))
            .selected_text(perm.label())
            .width(160.0)
            .show_ui(ui, |ui| {
                for p in Permission::ALL {
                    ui.selectable_value(&mut perm, p, p.label());
                }
            }); crate::widgets::name_only(ui, &combo_shown.response, "What it may do on its own"); combo_shown };
        crate::widgets::help_dot(ui, app.agents[idx].permission.blurb());
    });
    if perm != before {
        app.agents[idx].permission = perm;
        let msg = format!("Permission set to {}. {}", perm.label(), perm.blurb());
        app.say(&msg);
    }
    kv_row(ui, "Replies so far", &format!("{turns}"), FOG());
    kv_row(
        ui,
        "Now",
        match session {
            SessionState::Working => "working",
            SessionState::Paused => "paused",
            SessionState::Stopped => "stopped",
            SessionState::Ready => "resting",
        },
        tint,
    );

    ui.add_space(6.0);
    if provider.is_real() {
        crate::cap::today_section(ui, app, idx);
        ui.add_space(6.0);
    }
    section_label(ui, "context");
    let w = ui.available_width();
    context_gauge(ui, context_used, window, w - 8.0);
    if !provider.is_real() {
        ui.horizontal(|ui| {
            let said = match compacted {
                0 => "Not summarised yet".to_string(),
                1 => "Summarised once".to_string(),
                n => format!("Summarised {n} times"),
            };
            ui.label(RichText::new(said).color(FOG()).size(crate::theme::ts(11.0)));
            crate::widgets::help_dot(
                ui,
                if auto {
                    "When the conversation fills 82% of what the model can hold, Rookery summarises the older part, so a job never stops half-way."
                } else {
                    "Automatic summarising is off; you'll be asked when the conversation gets too long."
                },
            );
        });
    }
    ui.add_space(2.0);
    if provider.is_real() {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Summarised by the engine").color(FOG()).size(crate::theme::ts(11.0)));
            crate::widgets::help_dot(ui, "When the conversation gets long, the engine shortens the older part by itself.");
        });
    } else {
    // wraps whole pieces at the pane's narrowest, so nothing runs under its edge
    ui.horizontal_wrapped(|ui| {
        if action(ui, Icon::Gauge, "Summarise now", IRIS(), true).clicked() {
            app.compact_now();
        }
        let mut a = auto;
        if switch(ui, &mut a, IRIS(), "Summarise automatically").clicked() {
            app.agents[idx].auto_compact = a;
            app.say(if a { "Automatic summarising on" } else { "Automatic summarising off" });
        }
        ui.label(RichText::new("automatic").color(DIM()).size(crate::theme::ts(11.0)));
    });
    }

    ui.add_space(6.0);
    section_label(ui, "workspace");
    egui::Frame::none()
        .fill(BG_DEEP())
        .rounding(R_INNER)
        .inner_margin(egui::Margin::symmetric(8.0, 5.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.add(egui::Label::new(RichText::new(&workspace).color(FOG()).size(crate::theme::ts(11.0))).truncate());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    crate::widgets::help_dot(ui, "The agent works in this folder. What it reads here can be sent to its engine's company as part of the conversation.");
                });
            });
        });

    if provider.is_real() {
        ui.add_space(6.0);
        section_label(ui, "browser");
        let agent_id = app.agents[idx].id;
        let mut on = app.agents[idx].web;
        ui.horizontal(|ui| {
            if switch(ui, &mut on, LAUREL(), "Its own web browser").clicked() {
                app.agents[idx].web = on;
                app.say(if on { "Browser on from the next message" } else { "Browser off from the next message" });
            }
            ui.label(RichText::new("its own web browser").color(FOG()).size(crate::theme::ts(11.0)));
            crate::widgets::help_dot(ui, "A Chrome window of its own that you can watch, with its own sign-ins kept in Rookery's folder. It opens when the agent needs it, and it reaches the web even when the agent's commands can't.");
        });
        // a problem stays in plain view; the explanation is behind "?"
        if let Err(e) = app.browser_for(agent_id) {
            ui.label(RichText::new(e).color(AMBER()).size(crate::theme::ts(11.0)));
        }
        if on {
            browser_settings(ui, app, idx);
            let busy = app.browser_runs.contains(&agent_id) || app.teaching.is_some();
            if action(ui, Icon::Quill, "Teach a task", AMBER(), !busy).on_hover_text("Show it once in its own browser; it drafts a skill from what you did").on_disabled_hover_text("Its browser is busy, or a teaching is already going").clicked() {
                crate::showme_ui::open_setup(agent_id);
            }
        }
        // add-ons: which it has, one click to the page where they're set up
        ui.add_space(6.0);
        section_label(ui, "add-ons");
        let mine: Vec<String> = app.connectors.iter().filter(|c| c.agents.contains(&agent_id)).map(|c| if c.on { c.name.clone() } else { format!("{} (off)", c.name) }).collect();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
            if mine.is_empty() {
                ui.label(RichText::new("None. It gets an add-on only when you switch one on for it.").color(DIM()).size(crate::theme::ts(11.0)));
            }
            for n in &mine {
                chip(ui, None, n, IRIS());
            }
        });
        if crate::widgets::link(ui, if mine.is_empty() { "Add one in Add-ons" } else { "Manage in Add-ons" }).clicked() {
            app.tab = crate::model::Tab_::Library;
            crate::library::PAGE.with(|c| c.set(1));
            crate::library::FOR_AGENT.with(|c| c.set(Some(agent_id)));
        }
        // its own pages only: an agent's page shows only that agent
        if app.pages.iter().any(|p| p.agent_id == Some(agent_id)) {
            ui.add_space(6.0);
            section_label(ui, "pages");
            let pin = crate::pages::Pin::Agent(agent_id);
            if app.pages.iter().any(|p| p.agent_id == Some(agent_id) && p.pins.contains(&pin)) {
                crate::pages_ui::pinned(ui, app, pin);
            } else {
                let n = app.pages.iter().filter(|p| p.agent_id == Some(agent_id)).count();
                ui.label(RichText::new(format!("It keeps {n} page{}. Pin one here from its Pin menu.", if n == 1 { "" } else { "s" })).color(DIM()).size(crate::theme::ts(11.0)));
            }
            if crate::widgets::link(ui, "All pages in Library").clicked() {
                app.tab = crate::model::Tab_::Library;
                crate::library::PAGE.with(|c| c.set(5));
                crate::pages_ui::OPEN.with(|o| o.set(None));
            }
        }
    }

    ui.add_space(6.0);
    section_label(ui, "instructions");
    let trimmed = crate::truncate(&app.agents[idx].instructions.replace('\n', " "), 180);
    ui.label(RichText::new(trimmed).color(FOG()).size(crate::theme::ts(11.0)));
    ui.add_space(2.0);
    if action(ui, Icon::Quill, "Edit instructions", AMBER(), true).clicked() {
        crate::creator::edit_instructions(app, idx);
    }
}

fn memory_tab(ui: &mut egui::Ui, app: &mut App, idx: usize) {
    let agent_id = app.agents[idx].id;
    let name = app.agents[idx].name.clone();
    section_label(ui, "long-term memory");
    if !app.agents[idx].provider.is_real() {
        ui.label(RichText::new("Give this agent a real engine to use memory.").color(DIM()).size(crate::theme::ts(11.0)));
        return;
    }
    ui.horizontal(|ui| {
        crate::widgets::help_dot(ui, &format!(
            "{name} always reads its pinned facts and looks up the rest when it needs them. It adds and corrects facts itself; the ones you write or pin stay as you left them."
        ));
        let busy = app.review.as_ref().map(|r| r.agent);
        let mine = busy == Some(agent_id);
        if action(ui, Icon::Check, if mine { "Reviewing\u{2026}" } else { "Review now" }, IRIS(), busy.is_none()).clicked() {
            match app.start_review(agent_id, true) {
                Ok(()) => app.say(format!("Reviewing {name}'s memory")),
                Err(e) => app.say(e),
            }
        }
        let every = app.review_every;
        let left = if every == 0 { "Automatic review is off (Settings, General)".to_string() } else { format!("Also every {every} turns; {} so far", app.agents[idx].review_turns) };
        ui.label(RichText::new(left).color(DIM()).size(crate::theme::ts(11.0)));
    });
    ui.add_space(4.0);
    memory_list(ui, app, crate::memory::Owner::Agent(agent_id), &format!("{name} doesn't remember anything yet."));
}

/// The list of facts, with add, edit, pin and forget: an agent's or a room's.
pub(crate) fn memory_list(ui: &mut egui::Ui, app: &mut App, owner: crate::memory::Owner, empty: &str) {
    use crate::memory::{By, Op};
    let memories = app.memories(owner).cloned().unwrap_or_default();
    let mut act: Option<Op> = None;
    ui.horizontal(|ui| {
        let w = (ui.available_width() - 96.0).max(80.0);
        let field = crate::widgets::add_named_text(ui, egui::TextEdit::singleline(&mut app.memory_input).desired_width(w).hint_text("A fact to remember"), "A fact to remember");
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let can = !app.memory_input.trim().is_empty();
        if action(ui, Icon::Plus, "Add", LAUREL(), can).clicked() || (enter && can) {
            act = Some(Op::Add { text: app.memory_input.trim().to_string(), pinned: false });
        }
    });
    ui.add_space(6.0);
    if memories.is_empty() {
        ui.label(RichText::new(empty).color(DIM()).size(crate::theme::ts(11.0)));
    } else {
        let pinned = memories.iter().filter(|m| m.pinned).count();
        ui.label(
            RichText::new(format!("{} of {} facts \u{b7} {pinned} pinned, {} searchable", memories.len(), crate::memory::MAX_MEMORIES, memories.len() - pinned))
                .color(DIM())
                .size(crate::theme::ts(11.0)),
        );
        let over = app.pins_over_budget(owner);
        if over > 0 {
            ui.label(
                RichText::new(format!(
                    "Pinned facts are over the {}-character space: the {over} oldest pinned won't be in the brief. Unpin some, or shorten them.",
                    crate::memory::PIN_BUDGET
                ))
                .color(CORAL())
                .size(crate::theme::ts(11.0)),
            );
        }
    }
    for m in memories.iter().rev() {
        egui::Frame::none().fill(BG_DEEP()).rounding(R_INNER).inner_margin(egui::Margin::symmetric(8.0, 6.0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let editing = app.memory_edit.as_ref().map(|(id, _)| *id == m.id).unwrap_or(false);
            if editing {
                if let Some((_, text)) = app.memory_edit.as_mut() {
                    crate::widgets::add_named_text(ui, egui::TextEdit::multiline(text).desired_rows(2).desired_width(ui.available_width()), "Edit memory");
                }
                ui.horizontal(|ui| {
                    if quiet(ui, "Save").clicked() {
                        if let Some((id, text)) = app.memory_edit.clone() {
                            act = Some(Op::Update { id, text: Some(text), pinned: None });
                        }
                    }
                    if quiet(ui, "Cancel").clicked() {
                        app.memory_edit = None;
                    }
                });
            } else {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("#{}", m.id)).color(DIM()).size(crate::theme::ts(11.0)));
                    let (word, tint, tip) = if m.pinned {
                        ("pinned", AMBER(), "Always in the brief. Click to make it searchable.")
                    } else {
                        ("searchable", FOG(), "Found with recall. Click to pin it: always in the brief.")
                    };
                    let c = chip(ui, None, word, tint).rect;
                    let c = ui.interact(c, ui.id().with(("mem_pin", m.id)), egui::Sense::click());
                    crate::widgets::named(ui, &c, egui::WidgetType::Button, &format!("{word}: {tip}"), None);
                    if c.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked() {
                        act = Some(Op::Update { id: m.id, text: None, pinned: Some(!m.pinned) });
                    }
                    let by = match m.by {
                        By::Person => "you",
                        By::Agent => "agent",
                        By::Review => "review",
                    };
                    ui.label(RichText::new(format!("{} \u{b7} {by}", m.added)).color(DIM()).size(crate::theme::ts(11.0)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if crate::icons::icon_button(ui, Icon::Cross, CORAL(), 18.0, "Forget this").clicked() {
                            act = Some(Op::Forget { id: m.id });
                        }
                        if quiet(ui, "Edit").clicked() {
                            app.memory_edit = Some((m.id, m.text.clone()));
                        }
                    });
                });
                ui.add(egui::Label::new(RichText::new(m.text.as_str()).color(CREAM()).size(crate::theme::ts(12.0))).wrap());
            }
        });
        ui.add_space(4.0);
    }
    if let Some(op) = act {
        match app.change_memory(owner, &op, By::Person) {
            Ok(_) => {
                if matches!(op, Op::Add { .. }) {
                    app.memory_input.clear();
                }
                if matches!(op, Op::Update { text: Some(_), .. }) {
                    app.memory_edit = None;
                }
            }
            Err(e) => app.say(e),
        }
    }
}

/// The review's "Memory updated" row: click to see the changes, with Undo.
fn memory_row(ui: &mut egui::Ui, app: &mut App, idx: usize, m: &crate::model::Message) {
    let Some(MsgPart::Memory(part)) = app.agents[idx].parts.get(&m.id).cloned() else { return };
    let id = egui::Id::new(("memrow", idx, m.id));
    let open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let mut undo = false;
    let frame = egui::Frame::none()
        .fill(BG_PANEL())
        .rounding(egui::Rounding::same(R_INNER))
        .stroke(Stroke::new(0.7_f32, BG_LINE()))
        .inner_margin(egui::Margin::symmetric(10.0, 6.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(13.0), egui::Sense::hover());
                draw(ui.painter(), r, Icon::Dot, FOG(), 0.8);
                ui.label(RichText::new(part.summary()).color(CREAM()).size(crate::theme::ts(11.5)).strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(&m.time).color(DIM()).size(crate::theme::ts(10.5)));
                    if part.undone {
                        chip(ui, None, "undone", FOG());
                    }
                });
            });
            if open {
                ui.add_space(3.0);
                for c in &part.changes {
                    let line = match (&c.before, &c.after) {
                        (None, Some(a)) => format!("+ #{} {}{}", a.id, a.text, if a.pinned { " (pinned)" } else { "" }),
                        (Some(b), Some(a)) => format!("~ #{} {} \u{2192} {}", a.id, b.text, a.text),
                        (Some(b), None) => format!("\u{2212} #{} {}", b.id, b.text),
                        (None, None) => continue,
                    };
                    ui.add(egui::Label::new(RichText::new(line).color(FOG()).size(crate::theme::ts(11.5))).wrap());
                }
                if !part.undone {
                    ui.add_space(2.0);
                    if quiet(ui, "Undo").clicked() {
                        undo = true;
                    }
                }
            }
        });
    let hit = ui.interact(frame.response.rect, id.with("hit"), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    crate::widgets::named(ui, &hit, egui::WidgetType::Button, "Memory updated: show the changes", Some(open));
    if !undo && hit.clicked() {
        ui.data_mut(|d| d.insert_temp(id, !open));
    }
    if undo {
        app.undo_review(idx, m.id);
    }
    ui.add_space(3.0);
}

fn queue_tab(ui: &mut egui::Ui, app: &mut App, idx: usize) {
    let items = app.agents[idx].queue.clone();
    let paused = app.agents[idx].queue_paused;

    section_label(ui, "first in, first out");
    ui.label(
        RichText::new(
            "Jobs run in the order you gave them. Stopping puts the running job back at the front.",
        )
        .color(DIM())
        .size(crate::theme::ts(11.0)),
    );
    ui.add_space(4.0);

    ui.horizontal(|ui| {
        if paused {
            if action(ui, Icon::Play, "Run queue", LAUREL(), true).clicked() {
                app.agents[idx].queue_paused = false;
            }
        } else if action(ui, Icon::Pause, "Hold queue", AMBER(), true).clicked() {
            app.agents[idx].queue_paused = true;
        }
        if action(ui, Icon::Stop, "Cancel all", CORAL(), !items.is_empty()).clicked() {
            app.agents[idx].queue.retain(|q| q.state == QueueState::Done);
            app.say("Waiting jobs cleared");
        }
    });
    ui.add_space(4.0);

    if items.is_empty() {
        ui.label(
            RichText::new("Nothing waiting. Send a message and it lands here first.")
                .color(DIM())
                .size(crate::theme::ts(11.0)),
        );
        return;
    }

    egui::ScrollArea::vertical().drag_to_scroll(false)
        .id_salt(("queue", idx))
        .max_height(500.0)
        .show(ui, |ui| { crate::widgets::follow_focus(ui);
            for (i, q) in items.iter().enumerate() {
                let (col, word) = match q.state {
                    QueueState::Running => (LAUREL(), "running"),
                    QueueState::Waiting => (AMBER(), "waiting"),
                    QueueState::Done => (DIM(), "done"),
                };
                egui::Frame::none()
                    .fill(if q.state == QueueState::Running {
                        crate::theme::tinted(LAUREL(), 18)
                    } else {
                        BG_DEEP()
                    })
                    .rounding(R_INNER)
                    .inner_margin(egui::Margin::symmetric(8.0, 6.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(11.0), egui::Sense::hover());
                            draw(
                                ui.painter(),
                                r,
                                match q.state {
                                    QueueState::Running => Icon::Play,
                                    QueueState::Waiting => Icon::Dot,
                                    QueueState::Done => Icon::Check,
                                },
                                col,
                                0.75,
                            );
                            ui.label(RichText::new(format!("#{}", i + 1)).color(DIM()).size(crate::theme::ts(11.0)));
                            ui.label(RichText::new(word).color(col).size(crate::theme::ts(11.0)).strong());
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if q.state != QueueState::Done {
                                    let b = crate::icons::icon_button(ui, Icon::Stop, CORAL(), 18.0, "Drop this job");
                                    if b.clicked() {
                                        app.agents[idx].queue.retain(|x| x.id != q.id);
                                    }
                                    if quiet(ui, "up").clicked() {
                                        app.queue_move(idx, q.id, -1);
                                    }
                                    if quiet(ui, "down").clicked() {
                                        app.queue_move(idx, q.id, 1);
                                    }
                                    if q.state == QueueState::Running && !app.agents[idx].provider.is_real() && quiet(ui, "steer").clicked() {
                                        app.steer_agent(idx, "keep it short and show the query");
                                    }
                                }
                                ui.label(RichText::new(&q.added).color(DIM()).size(crate::theme::ts(11.0)));
                            });
                        });
                        ui.label(RichText::new(&q.text).color(CREAM()).size(crate::theme::ts(11.0)));
                    });
                ui.add_space(3.0);
            }
        });
}

fn files_tab(ui: &mut egui::Ui, app: &mut App, idx: usize) {
    section_label(ui, "transfers");
    let files = app.agents[idx].files.clone();
    if files.is_empty() && app.agents[idx].provider.is_real() {
        let ws = app.agents[idx].workspace.clone();
        ui.label(RichText::new("What this agent writes lands in its folder.").color(DIM()).size(crate::theme::ts(11.0)));
        ui.label(RichText::new(&ws).color(FOG()).size(crate::theme::ts(11.0)));
        if !ws.trim().is_empty() && action(ui, Icon::Paperclip, "Open the folder", FOG(), true).clicked() {
            let _ = std::process::Command::new("open").arg(crate::engines::expand_home(&ws)).spawn();
        }
        return;
    }
    if files.is_empty() {
        ui.label(
            RichText::new("No files yet. Ask the agent to hand one over and it appears here.")
                .color(DIM())
                .size(crate::theme::ts(11.0)),
        );
        return;
    }
    for f in files {
        egui::Frame::none()
            .fill(BG_DEEP())
            .rounding(R_INNER)
            .inner_margin(egui::Margin::symmetric(8.0, 7.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(24.0), egui::Sense::hover());
                    tile_at(ui, r, Icon::Paperclip, if f.done { LAUREL() } else { AMBER() });
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(RichText::new(&f.name).color(CREAM()).size(crate::theme::ts(11.5)));
                        ui.label(
                            RichText::new(format!(
                                "{} \u{00b7} {} \u{00b7} {}",
                                f.size,
                                f.to,
                                if f.done { "delivered" } else { "in progress" }
                            ))
                            .color(DIM())
                            .size(crate::theme::ts(11.0)),
                        );
                    });
                });
            });
        ui.add_space(3.0);
    }
    ui.add_space(4.0);
    ui.label(
        RichText::new(
            "An agent can hand a file to you, to another agent, or straight into the shared room.",
        )
        .color(DIM())
        .size(crate::theme::ts(11.0)),
    );
}

// ------------------------------------------------------------------ side panes

fn threads_pane(ui: &mut egui::Ui, app: &mut App, idx: usize) {
    let (name, turns, session, msg_count) = {
        let a = &app.agents[idx];
        (a.name.clone(), a.turns, a.session, a.messages.len())
    };

    section_label(ui, "threads");
    ui.label(
        RichText::new(
            "The main thread is the chat you see. Side threads keep separate jobs next to it without mixing their history.",
        )
        .color(DIM())
        .size(crate::theme::ts(11.0)),
    );
    ui.add_space(4.0);

    egui::Frame::none()
        .fill(BG_CARD())
        .rounding(R_INNER)
        .inner_margin(egui::Margin::symmetric(8.0, 7.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (r, _) = ui.allocate_exact_size(Vec2::splat(12.0), egui::Sense::hover());
                draw(ui.painter(), r, Icon::Dot, LAUREL(), 0.75);
                ui.label(RichText::new(&name).color(CREAM()).size(crate::theme::ts(12.0)).strong());
                ui.label(RichText::new("main").color(DIM()).size(crate::theme::ts(11.0)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (dot, word) = match session {
                        SessionState::Working => (LAUREL(), "live"),
                        SessionState::Paused => (AMBER(), "paused"),
                        SessionState::Stopped => (CORAL(), "stopped"),
                        SessionState::Ready => (FOG(), "resting"),
                    };
                    chip(ui, Some(Icon::Dot), word, dot);
                });
            });
            ui.label(
                RichText::new(format!(
                    "{turns} turn(s) \u{00b7} {msg_count} message(s) in this thread"
                ))
                .color(DIM())
                .size(crate::theme::ts(11.0)),
            );
        });

    ui.add_space(6.0);
    section_label(ui, "side threads");
    let threads = app.agents[idx].threads.clone();
    if threads.is_empty() {
        ui.label(
            RichText::new("None yet. Keep a side job off the main chat.")
                .color(DIM())
                .size(crate::theme::ts(11.0)),
        );
    } else {
        for t in &threads {
            egui::Frame::none()
                .fill(BG_DEEP())
                .rounding(R_INNER)
                .inner_margin(egui::Margin::symmetric(8.0, 7.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(12.0), egui::Sense::hover());
                        draw(ui.painter(), r, Icon::Room, IRIS(), 0.7);
                        // the count keeps its room; a long title ends in "…"
                        let count = format!("{} msg", t.messages.len());
                        let count_w = ui.fonts(|f| f.layout_no_wrap(count.clone(), egui::FontId::proportional(crate::theme::ts(11.0)), DIM()).size().x) + 10.0;
                        ui.allocate_ui(Vec2::new((ui.available_width() - count_w).max(40.0), 0.0), |ui| {
                            ui.add(egui::Label::new(RichText::new(&t.title).color(CREAM()).size(crate::theme::ts(11.5)).strong()).truncate()).on_hover_text(&t.title);
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(count).color(DIM()).size(crate::theme::ts(11.0)));
                        });
                    });
                    if let Some(last) = t.messages.last() {
                        ui.label(
                            RichText::new(format!(
                                "{}: {}",
                                last.who,
                                crate::truncate(&last.text, 64)
                            ))
                            .color(FOG())
                            .size(crate::theme::ts(11.0)),
                        );
                    }
                });
            ui.add_space(3.0);
        }
    }
    ui.add_space(4.0);
    if action(ui, Icon::Plus, "Start a side thread", FOG(), true).clicked() {
        app.start_side_thread(idx);
    }
}


// ------------------------------------------------------------------ notes

/// The first note waiting for the person, in full, under the top bar, with
/// "Got it" to clear it (and how many more wait). Not orange: it informs,
/// it doesn't ask for an answer.
fn notes_bar(ctx: &egui::Context, app: &mut App) {
    let Some(text) = app.notes.first().cloned() else { return };
    let more = app.notes.len() - 1;
    egui::TopBottomPanel::top("notes")
        .show_separator_line(false)
        .frame(egui::Frame::none().fill(BG_CARD()).inner_margin(egui::Margin::symmetric(24.0, 12.0)))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                draw(ui.painter(), r, Icon::Bell, crate::theme::BLUE(), 0.9);
                // the buttons keep their room; the words wrap in the rest
                let right = ui.fonts(|f| {
                    let w = |t: &str| f.layout_no_wrap(t.to_string(), crate::theme::text_font(12.5), FOG()).size().x;
                    w("Got it") + if more > 0 { w(&format!("{more} more")) + 16.0 } else { 0.0 }
                }) + 40.0;
                ui.allocate_ui(Vec2::new((ui.available_width() - right).max(160.0), 0.0), |ui| {
                    ui.add(egui::Label::new(RichText::new(&text).color(CREAM()).size(crate::theme::ts(12.5))).wrap());
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if crate::widgets::action(ui, Icon::Check, "Got it", CREAM(), true).clicked() {
                        app.notes.remove(0);
                    }
                    if more > 0 {
                        ui.label(RichText::new(format!("{more} more")).color(FOG()).size(crate::theme::ts(12.0)));
                    }
                });
            });
        });
}

// ------------------------------------------------------------------ toast

/// The short notice ("Session resumed"), in the top bar's free middle,
/// cut short with "…" to fit, so it never sits on a button or text.
fn toast_in(ui: &mut egui::Ui, app: &App, gap: egui::Rect) {
    let Some((text, born)) = app.toast.clone() else {
        return;
    };
    let gap = gap.shrink2(Vec2::new(12.0, 0.0));
    let (pad, icon, space) = (14.0, 13.0, 6.0);
    let room = gap.width() - 2.0 * pad - icon - space;
    if room < 60.0 {
        return;
    }
    let fade = (1.0 - (born - 2.6).max(0.0) / 0.6).clamp(0.0, 1.0);
    // a note in dark ink on the house: the same tag as "+N" on a room
    let ink = crate::canvas::hx(0xfdf3dc);
    let mut job = egui::text::LayoutJob::simple_singleline(text, egui::FontId::proportional(crate::theme::ts(14.0)), ink);
    job.wrap = egui::text::TextWrapping { max_width: room, max_rows: 1, break_anywhere: true, overflow_character: Some('\u{2026}') };
    let galley = ui.painter().layout_job(job);
    let w = galley.size().x + 2.0 * pad + icon + space;
    let h = galley.size().y + 18.0;
    let r = egui::Rect::from_center_size(gap.center(), Vec2::new(w, h));
    crate::work::spot_pub("toast".into(), r);
    let p = ui.painter();
    let tag = crate::canvas::hx(0x2a1606);
    p.rect(r, h / 2.0, crate::theme::tinted(tag, (240.0 * fade) as u8), Stroke::NONE);
    let ir = egui::Rect::from_min_size(egui::pos2(r.left() + pad, r.center().y - icon / 2.0), Vec2::splat(icon));
    draw(p, ir, Icon::Check, crate::canvas::hx(0xf6c453), 0.85);
    p.galley(egui::pos2(ir.right() + space, r.center().y - galley.size().y / 2.0), galley, ink);
}

// ------------------------------------------------------------------ diagnostics

fn diagnostics(ctx: &egui::Context, app: &mut App) {
    if !app.show_diag {
        return;
    }
    let mut open = true;
    crate::widgets::name_id(ctx, egui::Id::new("Diagnostics"), "Diagnostics");
    egui::Window::new("Diagnostics")
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .default_width(430.0)
        .frame(crate::theme::float_frame())
        .show(ctx, |ui| {
            ui.set_width(398.0);
            ui.label(
                RichText::new("A copy of what this app knows, with no messages, file names or keys in it.")
                    .color(FOG())
                    .size(crate::theme::ts(11.5)),
            );
            ui.add_space(6.0);
            section_label(ui, "agents");
            for a in app.agents.iter().take(8) {
                kv_row(
                    ui,
                    &format!("{} ({})", a.handle, a.provider.label()),
                    &format!(
                        "{} turns \u{00b7} {}% context \u{00b7} {} queue",
                        a.turns,
                        (a.context_share() * 100.0) as u32,
                        a.waiting()
                    ),
                    FOG(),
                );
            }
            ui.add_space(6.0);
            section_label(ui, "machine");
            kv_row(ui, "Model servers found", &app.servers.len().to_string(), FOG());
            kv_row(ui, "Where data lives", "this machine only", LAUREL());
            ui.add_space(8.0);
            if action(ui, Icon::Archive, "Save diagnostics file", AMBER(), true).clicked() {
                app.say("Diagnostics written next to the app, no message text inside");
            }
        });
    if !open {
        app.show_diag = false;
    }
}

// ------------------------------------------------------------------ name ideas



#[cfg(test)]
mod resize_tests {
    use super::*;
    use egui::{Event, Pos2, Rect};

    pub(crate) struct Frame {
        pub panel: Option<Rect>,
        pub cards: Vec<(Rect, Rect)>,
    }

    pub(crate) fn run(ctx: &egui::Context, app: &mut App, size: Vec2, events: Vec<Event>, panel: &str) -> Frame {
        crate::theme::CARDS.with(|c| c.borrow_mut().clear());
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, size));
        input.events = events;
        let _ = ctx.run(input, |ctx| {
            // Only the pass that's shown counts.
            crate::theme::CARDS.with(|c| c.borrow_mut().clear());
            shell(ctx, app)
        });
        let cards = crate::theme::CARDS.with(|c| c.borrow().clone());
        Frame { panel: egui::containers::panel::PanelState::load(ctx, egui::Id::new(panel)).map(|s| s.rect), cards }
    }

    fn agents_app() -> (egui::Context, App) {
        let mut app = App::demo();
        app.onboarded = true;
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        crate::theme::allow_relayout(&ctx);
        (ctx, app)
    }

    /// No card takes more room than it was given: nothing runs under the
    /// pane next to it, where it would be hidden.
    fn nothing_hidden(f: &Frame, what: &str) {
        for (given, took) in &f.cards {
            assert!(took.width() <= given.width() + 0.5, "{what}: a card given {given:?} took {took:?}");
        }
    }

    // (In the house there is no details pane to drag: an agent's room is
    // the words on the left and the room itself on the right, with About
    // in the words. These check that layout as the window changes size.)

    /// The words beside the scene keep a readable width, the scene keeps
    /// its share, and a second frame at the same size draws the same.
    fn steady(ctx: &egui::Context, app: &mut App, w: f32, what: &str) {
        let f = run(ctx, app, Vec2::new(w, 820.0), vec![], "text");
        let f2 = run(ctx, app, Vec2::new(w, 820.0), vec![], "text");
        nothing_hidden(&f, &format!("{what} at {w}"));
        let panel = f.panel.expect("the words beside the scene");
        assert!(panel.width() >= 340.0 - 0.5, "{what} at {w}: the words get {}", panel.width());
        assert!(w - panel.right() >= w * 0.4, "{what} at {w}: the scene gets {}", w - panel.right());
        assert_eq!(f.panel, f2.panel, "{what} at {w}: the words settle at once");
        let same = f.cards.len() == f2.cards.len() && f.cards.iter().zip(&f2.cards).all(|(a, b)| (a.1.min - b.1.min).length() < 0.5 && (a.1.max - b.1.max).length() < 0.5);
        assert!(same, "{what}: settled at {w}: {:?} then {:?}", f.cards, f2.cards);
    }

    fn widths() -> Vec<f32> {
        let mut v: Vec<f32> = (0..=52).map(|i| 1500.0 - i as f32 * 10.0).collect();
        v.extend((0..=52).map(|i| 980.0 + i as f32 * 10.0));
        v
    }

    #[test]
    fn an_agents_room_with_about_open_hides_nothing_while_the_window_is_resized() {
        let (ctx, mut app) = agents_app();
        app.house.in_agent = true;
        app.house.about = true;
        for w in widths() {
            steady(&ctx, &mut app, w, "about");
        }
    }

    #[test]
    fn an_agents_chat_and_home_hide_nothing_while_the_window_is_resized() {
        let (ctx, mut app) = agents_app();
        for w in widths() {
            steady(&ctx, &mut app, w, "home");
        }
        app.house.in_agent = true;
        for w in widths() {
            steady(&ctx, &mut app, w, "chat");
        }
    }

    #[test]
    fn a_room_with_its_board_hides_nothing_while_the_window_is_resized() {
        let (ctx, mut app) = agents_app();
        app.tab = Tab_::Channels;
        app.board_open = true;
        for w in widths() {
            steady(&ctx, &mut app, w, "room with its board");
        }
    }
}

#[cfg(test)]
mod resize_trace {
    use super::*;
    use egui::{Event, PointerButton, Pos2, Rect};

    fn run(ctx: &egui::Context, app: &mut App, size: Vec2, events: Vec<Event>) -> (Option<Rect>, Vec<(Rect, Rect)>) {
        crate::theme::CARDS.with(|c| c.borrow_mut().clear());
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, size));
        input.events = events;
        let _ = ctx.run(input, |ctx| {
            crate::theme::CARDS.with(|c| c.borrow_mut().clear());
            shell(ctx, app)
        });
        let cards = crate::theme::CARDS.with(|c| c.borrow().clone());
        (egui::containers::panel::PanelState::load(ctx, egui::Id::new("session_panel")).map(|s| s.rect), cards)
    }

    /// Writes what each frame looks like while the details pane's edge is
    /// dragged (RESIZE_TRACE=<file>): pointer x, pane edge, chat width given,
    /// chat width taken, the chat's bottom. Evidence only; never fails.
    #[test]
    #[ignore]
    fn trace_dragging_the_details_pane() {
        let Ok(out) = std::env::var("RESIZE_TRACE") else { return };
        let mut app = App::demo();
        app.onboarded = true;
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        #[allow(unused)]
        {
            ctx.options_mut(|o| o.max_passes = std::num::NonZeroUsize::new(4).unwrap());
        }
        let size = Vec2::new(1280.0, 820.0);
        for _ in 0..3 {
            run(&ctx, &mut app, size, vec![]);
        }
        let x0 = run(&ctx, &mut app, size, vec![]).0.unwrap().left();
        let y = 400.0;
        let press = |at: Pos2, down: bool| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: down, modifiers: Default::default() };
        run(&ctx, &mut app, size, vec![Event::PointerMoved(Pos2::new(x0, y)), press(Pos2::new(x0, y), true)]);
        let mut xs: Vec<f32> = (0..=20).map(|i| x0 + i as f32 * 6.0).collect();
        xs.extend((0..=110).map(|i| x0 + 120.0 - i as f32 * 6.0));
        let mut csv = String::from("frame,pointer_x,pane_left,chat_given,chat_taken,chat_bottom,pane_given,pane_taken\n");
        for (n, x) in xs.into_iter().enumerate() {
            let (panel, cards) = run(&ctx, &mut app, size, vec![Event::PointerMoved(Pos2::new(x, y))]);
            let (g, t) = cards.iter().copied().max_by(|a, b| a.0.width().total_cmp(&b.0.width())).unwrap();
            let (sg, st) = cards.iter().copied().find(|c| c.0.left() > g.left() + 1.0).unwrap_or((g, t));
            csv.push_str(&format!("{n},{x:.1},{:.1},{:.1},{:.1},{:.1},{:.1},{:.1}\n", panel.map_or(f32::NAN, |p| p.left()), g.width(), t.width(), t.bottom(), sg.width(), st.width()));
        }
        std::fs::write(out, csv).unwrap();
    }
}
