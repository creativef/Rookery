//! Every control can be found and used without seeing the screen: each one
//! that takes focus has a name VoiceOver reads, Tab reaches it, and a focus
//! ring shows where the keyboard is. Walked over every screen, popups open.

use egui::accesskit::{Action, NodeId, Role, TreeUpdate};
use egui::{Event, Key, Modifiers, Pos2, Rect, Shape, Vec2};

/// Every screen as a person sees it, with its popups open.
pub const SCREENS: &[&str] = &[
    "home",
    "onboarding-in",
    "library-files",
    "library-backups",
    "usage",
    "workflows-edit",
    "general",
    "appearance",
    "library-tables",
    "connectors",
    "room",
    "delete",
    "home-busy",
    "rooms",
    "house-room",
    "house-room-board",
    "agent",
    "about",
    "watch",
    "watch-agent",
    "builder-look",
    "home+eve",
    "house-room+eve",
    "agent+eve",
    "work+eve",
    "david-chat",
    "david-room",
    "david-room-at",
    "david-room-files",
    "david-room-files-panel",
    "david-room-preview",
    "room-board",
    "david-usage",
    "usage-empty",
    "work",
    "work-long",
    "schedule-demo",
    "library",
    "workflows",
    "workflows-run",
    "browser",
    "browser-signin",
    "agent-browser",
    "agent-mail",
    "agent-cap",
    "memory-v2",
    "convos",
    "convo-new",
    "convo-about",
    "threads",
    "queue",
    "settings",
    "general",
    "appearance",
    "own-theme",
    "notifications",
    "keyboard",
    "mac",
    "own-providers",
    "palette",
    "onboarding",
    "onboarding2",
    "new",
    "review",
    "edit",
    "delete",
    // added 2026-12-23: the night shift, second opinions, backup models,
    // the birds window, watching and taking over a browser, the doctor,
    // discussing a note and shared tables
    "nightshift-setup",
    "nightshift-plan",
    "nightshift-run",
    "nightshift-report",
    "changes",
    "limit-wait",
    "changes-secondop",
    "edit-secondop",
    "edit-backups",
    "perch",
    "browser-watch",
    "browser-human",
    "settings-doctor",
    "room-discuss",
    "library-tables",
];

fn screen(view: &str) -> (egui::Context, crate::model::App) {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    crate::theme::allow_relayout(&ctx);
    ctx.enable_accesskit();
    let mut app = crate::model::App::demo();
    app.onboarded = true;
    crate::apply_view(&mut app, view);
    (ctx, app)
}

struct Frame {
    tree: TreeUpdate,
    shapes: Vec<(Rect, f32)>,
}

fn frame(ctx: &egui::Context, app: &mut crate::model::App, events: Vec<Event>) -> Frame {
    let mut input = egui::RawInput::default();
    input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0)));
    input.events = events;
    let o = ctx.run(input, |ctx| crate::shell::shell(ctx, app));
    let mut shapes = Vec::new();
    for c in &o.shapes {
        strokes(&c.shape, &mut shapes);
    }
    Frame { tree: o.platform_output.accesskit_update.expect("accesskit is on"), shapes }
}

fn strokes(s: &Shape, out: &mut Vec<(Rect, f32)>) {
    match s {
        Shape::Vec(v) => v.iter().for_each(|x| strokes(x, out)),
        Shape::Rect(r) if r.stroke.width > 0.0 && r.stroke.color.a() > 0 => out.push((r.rect, r.stroke.width)),
        _ => {}
    }
}

fn settle(view: &str) -> (egui::Context, crate::model::App, Frame) {
    let (ctx, mut app) = screen(view);
    let mut last = None;
    for _ in 0..4 {
        last = Some(frame(&ctx, &mut app, vec![]));
    }
    (ctx, app, last.unwrap())
}

fn rect_of(b: egui::accesskit::Rect) -> Rect {
    Rect::from_min_max(Pos2::new(b.x0 as f32, b.y0 as f32), Pos2::new(b.x1 as f32, b.y1 as f32))
}

/// The controls on screen that take focus but say nothing.
fn unnamed(tree: &TreeUpdate) -> Vec<String> {
    let mut out = Vec::new();
    for (_, n) in &tree.nodes {
        if !n.supports_action(Action::Focus) {
            continue;
        }
        let Some(b) = n.bounds() else { continue };
        // a resize edge between panes is a handle, not a control
        if (b.x1 - b.x0).min(b.y1 - b.y0) < 3.0 {
            continue;
        }
        let name = n.name().unwrap_or_default();
        let labelled = !n.labelled_by().is_empty();
        let text_box = matches!(n.role(), Role::TextInput | Role::MultilineTextInput | Role::SearchInput);
        let value = if text_box { "" } else { n.value().unwrap_or_default() };
        if name.trim().is_empty() && value.trim().is_empty() && !labelled {
            out.push(format!("{:?} at {:?}", n.role(), (b.x0 as i32, b.y0 as i32, (b.x1 - b.x0) as i32, (b.y1 - b.y0) as i32)));
        }
    }
    out
}

#[test]
fn every_control_on_every_screen_has_a_name_voiceover_can_read() {
    let mut problems = Vec::new();
    for view in SCREENS.iter().chain(crate::projects_demo::VIEWS) {
        let (_, _, f) = settle(view);
        for p in unnamed(&f.tree) {
            problems.push(format!("{view}: {p}"));
        }
    }
    assert!(problems.is_empty(), "{} controls without a name:\n{}", problems.len(), problems.join("\n"));
}

/// Tab through a screen: every control is reached, and wherever the focus
/// lands a ring is drawn around it.
fn tab_walk(view: &str) -> (usize, usize, Vec<String>) {
    let (ctx, mut app, first) = settle(view);
    // over a sheet, Tab stays in the sheet: only its controls count
    let sheet = ["project_sheet", "shift_sheet", "note_sheet", "card_sheet", "changes_sheet", "delete_agent"].iter().find_map(|n| {
        let id = egui::Id::new(*n);
        ctx.memory(|m| m.areas().visible_layer_ids().iter().any(|l| l.id == id).then(|| m.area_rect(id)).flatten())
    });
    let inside = |b: egui::accesskit::Rect| sheet.is_none_or(|s| s.expand(1.0).contains_rect(rect_of(b)));
    let focusable: usize = first.tree.nodes.iter().filter(|(_, n)| n.supports_action(Action::Focus) && n.bounds().is_some_and(|b| (b.x1 - b.x0).min(b.y1 - b.y0) >= 3.0 && inside(b))).count();
    let mut seen: std::collections::HashSet<NodeId> = Default::default();
    let mut no_ring = Vec::new();
    let tab = Event::Key { key: Key::Tab, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
    let mut nodes: std::collections::HashMap<NodeId, egui::accesskit::Node> = first.tree.nodes.into_iter().collect();
    for _ in 0..(focusable * 2 + 4) {
        let f = frame(&ctx, &mut app, vec![tab.clone()]);
        for (id, n) in f.tree.nodes {
            nodes.insert(id, n);
        }
        let focus = f.tree.focus;
        let Some(n) = nodes.get(&focus) else { continue };
        let Some(b) = n.bounds() else { continue };
        let r = rect_of(b);
        if !n.supports_action(Action::Focus) || r.width().min(r.height()) < 3.0 {
            continue;
        }
        seen.insert(focus);
        // a ring: a stroked outline hugging the control (within a few points)
        let ringed = f.shapes.iter().any(|(s, w)| *w >= 1.0 && s.expand(0.5).contains_rect(r.shrink(1.0)) && r.expand(6.0).contains_rect(*s));
        if !ringed {
            no_ring.push(format!("{:?} \"{}\" at {:?}", n.role(), n.name().unwrap_or_default(), (r.min.x as i32, r.min.y as i32, r.width() as i32, r.height() as i32)));
        }
    }
    no_ring.sort();
    no_ring.dedup();
    (focusable, seen.len(), no_ring)
}

#[test]
fn tab_reaches_every_control_and_a_ring_shows_where_the_focus_is() {
    let mut problems = Vec::new();
    for view in ["david-chat", "convos", "convo-about", "david-room-files", "david-room-files-panel", "david-usage", "work", "library", "workflows", "settings", "schedule-demo", "nightshift-setup", "nightshift-report", "settings-doctor", "room-discuss", "library-tables", "browser-human", "projects", "project-new-pick", "project-plan", "project-plan-team", "project-plan-tools", "project-plan-tools-no", "project-plan-signin", "project-plan-fit", "project-look-tell", "project-signin", "project-signin-missed", "project-no-commands", "project-stage-empty", "project-ahead", "project-plan-hires", "project-plan-aside", "project-hires", "project-dash", "project-dash-folder", "project-proof", "project-finished"] {
        let (focusable, reached, no_ring) = tab_walk(view);
        if reached < focusable {
            problems.push(format!("{view}: Tab reached {reached} of {focusable} controls"));
        }
        for p in no_ring {
            problems.push(format!("{view}: no focus ring on {p}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}


#[test]
fn tab_scrolls_a_hidden_control_into_view() {
    // Backups is longer than the window (the skills page now fits on one
    // screen): tab well past the fold, then the focused control must be on
    // screen (inside the window) after a few frames
    let (ctx, mut app, first) = settle("library-backups");
    let n = first.tree.nodes.iter().filter(|(_, n)| n.supports_action(Action::Focus)).count();
    let tab = Event::Key { key: Key::Tab, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
    let mut checked = 0;
    for i in 0..n.min(60) {
        frame(&ctx, &mut app, vec![tab.clone()]);
        let mut f = frame(&ctx, &mut app, vec![]);
        for _ in 0..30 { f = frame(&ctx, &mut app, vec![]); }
        if i < 10 { continue; }
        let Some(node) = f.tree.nodes.iter().find(|(id, _)| *id == f.tree.focus).map(|(_, n)| n.clone()) else { continue };
        let Some(b) = node.bounds() else { continue };
        assert!(b.y0 >= -1.0 && b.y1 <= 901.0, "focused {:?} {:?} is off screen at y {}..{}", node.role(), node.name(), b.y0, b.y1);
        checked += 1;
    }
    assert!(checked > 10, "only {checked} controls checked");
}


// ------------------------------------------------------------ words on a button

/// The colour a piece of text is really painted in.
fn painted(t: &egui::epaint::TextShape) -> egui::Color32 {
    if let Some(c) = t.override_text_color {
        return c;
    }
    let c = t.galley.job.sections.first().map(|s| s.format.color).unwrap_or(t.fallback_color);
    if c == egui::Color32::PLACEHOLDER { t.fallback_color } else { c }
}

fn texts_and_fills(s: &Shape, texts: &mut Vec<(usize, Rect, egui::Color32, String)>, fills: &mut Vec<(usize, Rect, egui::Color32)>, at: usize) {
    match s {
        Shape::Vec(v) => v.iter().for_each(|x| texts_and_fills(x, texts, fills, at)),
        Shape::Text(t) => {
            let words: String = t.galley.rows.iter().flat_map(|r| r.glyphs.iter().map(|g| g.chr)).collect();
            if !words.trim().is_empty() {
                texts.push((at, t.galley.rect.translate(t.pos.to_vec2()), painted(t), words.trim().to_string()));
            }
        }
        Shape::Rect(r) if r.fill.a() == 255 => fills.push((at, r.rect, r.fill)),
        _ => {}
    }
}

/// The words on every accent-filled or orange-filled button, measured as
/// painted against the fill painted under them, in light and dark and with
/// every accent: at least 4.5:1.
#[test]
fn words_on_a_filled_button_read_at_four_and_a_half_to_one_in_both_modes() {
    let views = ["nightshift-setup", "nightshift-plan", "new", "edit", "edit-backups", "room-discuss", "changes-secondop", "browser-human", "david-chat", "room-board", "projects", "project-new", "project-plan-team", "project-plan-tools", "project-plan-tools-no", "project-plan-signin", "project-plan-fit", "project-look-tell", "project-signin", "project-signin-missed", "project-no-commands", "project-stage-empty", "project-ahead", "project-plan-hires", "project-plan-aside", "project-hires", "project-dash", "project-money"];
    let mut bad = Vec::new();
    let mut seen = 0;
    for dark in [false, true] {
        {
            for view in views {
                let ctx = egui::Context::default();
                crate::theme::install_fonts(&ctx);
                crate::theme::allow_relayout(&ctx);
                crate::theme::test_mode(dark);
                crate::theme::apply(&ctx);
                let mut app = crate::model::App::demo();
                app.onboarded = true;
                crate::apply_view(&mut app, view);
                let mut o = None;
                for f in 0..6 {
                    let mut input = egui::RawInput::default();
                    input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0)));
                    // time moves on, so sheets finish fading in
                    input.time = Some(f as f64 * 0.25);
                    crate::theme::test_mode(dark);
                    o = Some(ctx.run(input, |ctx| crate::shell::shell(ctx, &mut app)));
                }
                let (button, ember) = (crate::theme::accent_bright(), crate::theme::EMBER());
                let (mut texts, mut fills) = (Vec::new(), Vec::new());
                for (i, c) in o.unwrap().shapes.iter().enumerate() {
                    texts_and_fills(&c.shape, &mut texts, &mut fills, i);
                }
                for (at, r, col, words) in &texts {
                    // the last solid fill painted under these words
                    let Some((_, _, under)) = fills.iter().rev().find(|(fa, fr, _)| fa <= at && fr.contains_rect(r.shrink(1.0))) else { continue };
                    if *under != button && *under != ember {
                        continue;
                    }
                    seen += 1;
                    let ratio = crate::theme::contrast(*col, *under);
                    if ratio < 4.5 {
                        bad.push(format!("{} {view}: \u{201c}{words}\u{201d} {ratio:.2}:1", if dark { "dark" } else { "light" }));
                    }
                }
            }
        }
    }
    crate::theme::test_mode(true);
    bad.sort();
    bad.dedup();
    assert!(seen > 10, "only {seen} button words found");
    assert!(bad.is_empty(), "{} hard to read:\n{}", bad.len(), bad.join("\n"));
}

/// Every piece of text painted on a screen: where, in what colour, what.
fn painted_texts(view: &str, prep: impl Fn(&mut crate::model::App)) -> Vec<(Rect, egui::Color32, String)> {
    painted_texts_at(view, Vec2::new(1440.0, 900.0), prep)
}

fn painted_texts_at(view: &str, size: Vec2, prep: impl Fn(&mut crate::model::App)) -> Vec<(Rect, egui::Color32, String)> {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    crate::theme::allow_relayout(&ctx);
    let mut app = crate::model::App::demo();
    app.onboarded = true;
    crate::apply_view(&mut app, view);
    prep(&mut app);
    let mut o = None;
    for f in 0..6 {
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, size));
        input.time = Some(f as f64 * 0.25);
        crate::theme::set_text_scale(&ctx, app.text_size);
        o = Some(ctx.run(input, |ctx| crate::shell::shell(ctx, &mut app)));
    }
    crate::theme::set_text_scale(&ctx, 100);
    // only what can be seen: a text scrolled out of its clip doesn't count
    let mut out = Vec::new();
    for (i, c) in o.unwrap().shapes.iter().enumerate() {
        let (mut texts, mut fills) = (Vec::new(), Vec::new());
        texts_and_fills(&c.shape, &mut texts, &mut fills, i);
        out.extend(texts.into_iter().filter(|(_, r, _, _)| c.clip_rect.expand(1.0).contains_rect(*r)).map(|(_, r, c, w)| (r, c, w)));
    }
    out
}

/// Orange means "this needs you". A second opinion that sent work back
/// to be fixed (another agent is already on it) isn't that.
#[test]
fn a_second_opinion_sending_work_back_is_not_painted_orange() {
    let texts = painted_texts("changes-secondop", |_| {});
    assert!(texts.iter().any(|(_, _, w)| w == "Sent back"), "the Changes card shows its second opinion");
    let orange: Vec<&String> = texts.iter().filter(|(_, c, w)| *c == crate::theme::EMBER() && w == "Sent back").map(|(_, _, w)| w).collect();
    assert!(orange.is_empty(), "painted orange: {orange:?}");
}

/// The morning report puts what needs the person first, and its headline
/// says so (not a plain green "Finished").
#[test]
fn the_morning_report_leads_with_what_needs_you() {
    let texts = painted_texts("nightshift-report", |_| {});
    let app = { let mut a = crate::model::App::demo(); crate::apply_view(&mut a, "nightshift-report"); a };
    let s = &app.shifts[0];
    let need = s.tasks.iter().find(|t| t.state == crate::nightshift::TaskState::NeedsYou).map(|t| t.title.clone()).unwrap();
    let y = |w: &str| texts.iter().find(|(_, _, x)| x == w).map(|(r, _, _)| r.min.y);
    let need_y = y(&need).expect("the task that needs you is in sight");
    for t in s.tasks.iter().filter(|t| t.state == crate::nightshift::TaskState::Done) {
        if let Some(done_y) = y(&t.title) {
            assert!(need_y < done_y, "{need} is below #{}", t.n);
        }
    }
    let head = texts.iter().find(|(_, _, w)| w.starts_with("Good morning")).expect("a headline");
    assert!(head.2.contains("1 needs you"), "headline: {:?}", head.2);
    assert_eq!(head.1, crate::theme::EMBER(), "it needs the person, so it's the needs-you colour");
}

/// While a shift runs: what's spent, what's set aside for the running
/// tasks, and what's left are all said.
#[test]
fn a_running_night_shift_says_what_is_spent_set_aside_and_left() {
    let texts = painted_texts("nightshift-run", |a| {
        if let Some(t) = a.shifts[0].tasks.iter_mut().find(|t| t.state == crate::nightshift::TaskState::Running) {
            t.reserved = 0.60;
        }
    });
    let line = texts.iter().map(|(_, _, w)| w.as_str()).find(|w| w.contains("spent")).expect("a summary line").to_string();
    assert!(line.contains("set aside") && line.contains("left"), "{line}");
    assert!(texts.iter().any(|(_, _, w)| w.contains(", waits for ")), "the task still to do doesn't say what it waits for");
}

// ------------------------------------------------------------ the workflow canvas by keyboard

fn node_named(tree: &std::collections::HashMap<NodeId, egui::accesskit::Node>, name: &str) -> Option<NodeId> {
    tree.iter().find(|(_, n)| n.name().as_deref() == Some(name)).map(|(id, _)| *id)
}

fn action(target: NodeId, a: Action) -> Event {
    Event::AccessKitActionRequest(egui::accesskit::ActionRequest { action: a, target, data: None })
}

fn key(k: Key, m: Modifiers) -> Event {
    Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: m }
}

/// Without a mouse: Tab to a step selects it; the arrow keys move it
/// (Shift for bigger steps); the panel connects it to another step and
/// takes a link away; Delete removes it. Every one of these has a name.
#[test]
fn the_workflow_canvas_works_from_the_keyboard() {
    let (ctx, mut app, first) = settle("workflows-edit");
    let mut tree: std::collections::HashMap<NodeId, egui::accesskit::Node> = first.tree.nodes.into_iter().collect();
    let step = |ctx: &egui::Context, app: &mut crate::model::App, ev: Vec<Event>, tree: &mut std::collections::HashMap<NodeId, egui::accesskit::Node>| {
        let f = frame(ctx, app, ev);
        for (id, n) in f.tree.nodes {
            tree.insert(id, n);
        }
        let _ = frame(ctx, app, vec![]);
        f.tree.focus
    };
    let fi = app.flow_sel;
    // an agent step with nothing leading out of it
    let s = app.flows[fi].steps.iter().find(|s| s.kind == crate::flow::StepKind::Agent && !app.flows[fi].links.iter().any(|l| l.from == s.id)).cloned()
        .or_else(|| app.flows[fi].steps.iter().find(|s| s.kind == crate::flow::StepKind::Agent).cloned())
        .expect("an agent step");
    let name = tree.iter().find(|(_, n)| n.name().is_some_and(|x| x.starts_with(&format!("Step {}:", s.name)))).map(|(id, _)| *id).expect("the step has a name");
    // focus it: it becomes the selected step
    step(&ctx, &mut app, vec![action(name, Action::Focus)], &mut tree);
    assert_eq!(app.flow_step_sel, s.id, "focusing a step selects it");
    // arrows move it, and the focus stays on it
    let (x0, y0) = (s.x, s.y);
    let focus = step(&ctx, &mut app, vec![key(Key::ArrowRight, Modifiers::NONE)], &mut tree);
    step(&ctx, &mut app, vec![key(Key::ArrowDown, Modifiers::SHIFT)], &mut tree);
    let moved = app.flows[fi].step(s.id).unwrap().clone();
    assert!(moved.x > x0 && moved.y > y0 + 20.0, "moved from {x0},{y0} to {},{}", moved.x, moved.y);
    assert_eq!(focus, name, "the arrows don't move the focus away");
    // connect it from the panel
    let before = app.flows[fi].links.len();
    let target = app.flows[fi].steps.iter().find(|t| app.flows[fi].can_link(s.id, t.id).is_ok()).map(|t| t.name.clone()).expect("somewhere to connect to");
    let connect = node_named(&tree, &format!("Connect to {target}")).expect("a named Connect button in the panel");
    step(&ctx, &mut app, vec![action(connect, Action::Default)], &mut tree);
    assert_eq!(app.flows[fi].links.len(), before + 1, "connected");
    // and take the link away again
    let remove = node_named(&tree, &format!("Remove the link from {} to {target}", s.name)).expect("a named Remove button for the link");
    step(&ctx, &mut app, vec![action(remove, Action::Default)], &mut tree);
    assert_eq!(app.flows[fi].links.len(), before, "disconnected");
    // Delete removes the focused step
    step(&ctx, &mut app, vec![action(name, Action::Focus)], &mut tree);
    step(&ctx, &mut app, vec![key(Key::Delete, Modifiers::NONE)], &mut tree);
    assert!(app.flows[fi].step(s.id).is_none(), "Delete removed it");
}

/// The loop steps read out what they are and where they've got to, and a
/// Repeat can be added, connected and removed from the keyboard too.
#[test]
fn a_repeat_step_works_from_the_keyboard_and_says_its_round() {
    let (ctx, mut app, first) = settle("workflows-loop");
    let mut tree: std::collections::HashMap<NodeId, egui::accesskit::Node> = first.tree.nodes.into_iter().collect();
    let names: Vec<String> = tree.values().filter_map(|n| n.name().map(|s| s.to_string())).collect();
    assert!(names.iter().any(|n| n.starts_with("Step Until it's good: repeat, round 2 of 4")), "{:?}", names.iter().filter(|n| n.starts_with("Step")).collect::<Vec<_>>());
    assert!(names.iter().any(|n| n.starts_with("Step Draft: agent step")));
    let step = |ctx: &egui::Context, app: &mut crate::model::App, ev: Vec<Event>, tree: &mut std::collections::HashMap<NodeId, egui::accesskit::Node>| {
        let f = frame(ctx, app, ev);
        for (id, n) in f.tree.nodes {
            tree.insert(id, n);
        }
        let _ = frame(ctx, app, vec![]);
    };
    // a new Repeat, from the keyboard: stop the run first so it can be edited
    app.flows[app.flow_sel].runs.clear();
    step(&ctx, &mut app, vec![], &mut tree);
    let fi = app.flow_sel;
    let before = app.flows[fi].steps.len();
    crate::workflows::add_step(&mut app, crate::flow::StepKind::Repeat);
    step(&ctx, &mut app, vec![], &mut tree);
    assert_eq!(app.flows[fi].steps.len(), before + 1);
    let rep = app.flows[fi].steps.last().unwrap().clone();
    assert_eq!(app.flow_step_sel, rep.id, "the new step is chosen");
    let name = tree.iter().find(|(_, n)| n.name().is_some_and(|x| x.starts_with(&format!("Step {}:", rep.name)))).map(|(id, _)| *id).expect("named");
    step(&ctx, &mut app, vec![action(name, Action::Focus)], &mut tree);
    // connect what it repeats, from the panel
    let target = app.flows[fi].steps.iter().find(|t| app.flows[fi].can_link(rep.id, t.id).is_ok() && t.kind == crate::flow::StepKind::Output).map(|t| t.name.clone()).expect("an output to connect to");
    let connect = node_named(&tree, &format!("Connect to {target}")).expect("a named Connect button");
    step(&ctx, &mut app, vec![action(connect, Action::Default)], &mut tree);
    assert!(app.flows[fi].links.iter().any(|l| l.from == rep.id && l.branch == Some(true)), "the first link is what it repeats");
    step(&ctx, &mut app, vec![action(name, Action::Focus)], &mut tree);
    step(&ctx, &mut app, vec![key(Key::Delete, Modifiers::NONE)], &mut tree);
    assert!(app.flows[fi].step(rep.id).is_none());
}

/// Every kind of step can be added from the "+ Add step" menu, chosen,
/// moved, connected and deleted with the keyboard and VoiceOver alone.
#[test]
fn every_step_kind_works_from_the_keyboard() {
    use crate::flow::StepKind;
    for kind in StepKind::ADDABLE {
        let (ctx, mut app, first) = settle("workflows-edit");
        let mut tree: std::collections::HashMap<NodeId, egui::accesskit::Node> = first.tree.nodes.into_iter().collect();
        let step = |ctx: &egui::Context, app: &mut crate::model::App, ev: Vec<Event>, tree: &mut std::collections::HashMap<NodeId, egui::accesskit::Node>| {
            let f = frame(ctx, app, ev);
            for (id, n) in f.tree.nodes {
                tree.insert(id, n);
            }
            let g = frame(ctx, app, vec![]);
            for (id, n) in g.tree.nodes {
                tree.insert(id, n);
            }
        };
        let fi = app.flow_sel;
        app.flows[fi].runs.clear();
        let before = app.flows[fi].steps.len();
        // the menu, then the kind, both by their names
        let menu = node_named(&tree, "+ Add step").expect("the Add step menu has a name");
        step(&ctx, &mut app, vec![action(menu, Action::Default)], &mut tree);
        let shown = frame(&ctx, &mut app, vec![]);
        let item = shown
            .tree
            .nodes
            .iter()
            .find(|(_, n)| n.name().as_deref() == Some(kind.label()) && n.role() == egui::accesskit::Role::Button)
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("{} in the open menu: {:?}", kind.label(), shown.tree.nodes.iter().filter_map(|(_, n)| n.name()).collect::<Vec<_>>()));
        step(&ctx, &mut app, vec![action(item, Action::Default)], &mut tree);
        assert_eq!(app.flows[fi].steps.len(), before + 1, "{kind:?} added");
        let new = app.flows[fi].steps.last().unwrap().clone();
        assert_eq!(new.kind, kind);
        // chosen by focus
        app.flow_step_sel = 0;
        step(&ctx, &mut app, vec![], &mut tree);
        let name = tree.iter().find(|(_, n)| n.name().is_some_and(|x| x.starts_with(&format!("Step {}:", new.name)))).map(|(id, _)| *id).unwrap_or_else(|| panic!("{kind:?} named"));
        step(&ctx, &mut app, vec![action(name, Action::Focus)], &mut tree);
        assert_eq!(app.flow_step_sel, new.id, "{kind:?} chosen by focus");
        // moved by arrows
        let (x0, y0) = (new.x, new.y);
        step(&ctx, &mut app, vec![key(Key::ArrowRight, Modifiers::NONE)], &mut tree);
        step(&ctx, &mut app, vec![key(Key::ArrowDown, Modifiers::SHIFT)], &mut tree);
        let moved = app.flows[fi].step(new.id).unwrap().clone();
        assert!(moved.x > x0 && moved.y > y0, "{kind:?} moved");
        // connected: out of it where it can lead on, else into it from another step
        let links = app.flows[fi].links.len();
        let out = app.flows[fi].steps.iter().find(|t| app.flows[fi].can_link(new.id, t.id).is_ok()).map(|t| t.name.clone());
        if let Some(target) = out {
            let b = node_named(&tree, &format!("Connect to {target}")).unwrap_or_else(|| panic!("{kind:?}: Connect to {target}"));
            step(&ctx, &mut app, vec![action(b, Action::Default)], &mut tree);
        } else if kind != StepKind::Note {
            let from = app.flows[fi].steps.iter().find(|t| app.flows[fi].can_link(t.id, new.id).is_ok()).cloned().unwrap_or_else(|| panic!("{kind:?}: something can lead into it"));
            let other = tree.iter().find(|(_, n)| n.name().is_some_and(|x| x.starts_with(&format!("Step {}:", from.name)))).map(|(id, _)| *id).unwrap();
            step(&ctx, &mut app, vec![action(other, Action::Focus)], &mut tree);
            let b = node_named(&tree, &format!("Connect to {}", new.name)).unwrap_or_else(|| panic!("{kind:?}: Connect to {} from {} (sel {}): {:?}", new.name, from.name, app.flow_step_sel, tree.values().filter_map(|n| n.name()).filter(|n| n.starts_with("Connect")).collect::<Vec<_>>()));
            step(&ctx, &mut app, vec![action(b, Action::Default)], &mut tree);
        }
        if kind != StepKind::Note {
            assert_eq!(app.flows[fi].links.len(), links + 1, "{kind:?} connected");
        }
        // deleted
        step(&ctx, &mut app, vec![action(name, Action::Focus)], &mut tree);
        step(&ctx, &mut app, vec![key(Key::Delete, Modifiers::NONE)], &mut tree);
        assert!(app.flows[fi].step(new.id).is_none(), "{kind:?} deleted");
    }
}

/// A routine that was just opened shows no red: what's missing reads as
/// a calm hint until the person changes something.
#[test]
fn a_new_routine_form_shows_no_error_before_anything_is_entered() {
    let texts = painted_texts("routine-webhook", |a| {
        if let Some(f) = a.routine_form.as_mut() {
            f.agent_id = 0;
        }
    });
    let hint = texts.iter().find(|(_, _, w)| w.contains("an agent that runs on")).expect("it still says what to do");
    assert_ne!(hint.1, crate::theme::CORAL(), "red before anything was typed: {:?}", hint.2);
}

/// "Plan it" stays in sight at the bottom of the night shift sheet, even
/// at 140% text on a small window where the form scrolls.
#[test]
fn plan_it_stays_in_sight_at_large_text() {
    for size in [Vec2::new(980.0, 640.0), Vec2::new(1190.0, 760.0)] {
        let texts = painted_texts_at("nightshift-setup+text140", size, |a| a.shift_setup.goal = "Draft three posts".into());
        let b = texts.iter().find(|(_, _, w)| w == "Plan it").map(|(r, _, _)| *r);
        assert!(b.is_some_and(|r| r.bottom() <= size.y && r.top() >= 0.0), "at {size:?}: Plan it at {b:?}");
    }
}

/// Small things: "Aa" grows with the text size; ten or more unread
/// reads "9+"; the birds window says "Allow once", like the cards.
#[test]
fn aa_grows_unread_says_nine_plus_and_allow_says_once() {
    // (the "Aa" button left with the old top bar: text size is in Settings
    // and on Cmd + and Cmd -, see docs/house-plan.md)
    let t = painted_texts("home", |a| a.agents.iter_mut().for_each(|x| x.unread = 12)); // Home's list carries the counts
    assert!(t.iter().any(|(_, _, w)| w == "9+"), "12 unread doesn't read 9+");
    let t = painted_texts("perch", |_| {});
    assert!(!t.iter().any(|(_, _, w)| w == "Allow"), "a bare Allow in the birds window");
    assert!(t.iter().any(|(_, _, w)| w == "Allow once"), "no Allow once in the birds window");
}

