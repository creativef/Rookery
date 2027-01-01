//! Nothing drawn on top of anything else: every screen is drawn as a person
//! sees it (long names, markdown roles, paused and queued agents, a toast)
//! at three window sizes, and no two pieces of text may cross, nor a piece
//! of text and a thin bar.

use egui::{Pos2, Rect, Shape, Vec2};

#[derive(Debug, Clone)]
struct Piece {
    text: String,
    rect: Rect,
    /// Drawing order: what comes later lies on top.
    seq: usize,
    /// The letters' own band (a row is taller than its letters, by the
    /// line's leading), cut to what is seen: what counts against a box.
    ink: Rect,
}

thread_local! {
    /// Buttons, chips and other small filled boxes on the screen being
    /// checked, with their drawing order: text must sit wholly inside one or
    /// clear of it, never across its edge or under it.
    static BOXES: std::cell::RefCell<Vec<(Rect, usize)>> = const { std::cell::RefCell::new(Vec::new()) };
    static SEQ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn next_seq() -> usize {
    SEQ.with(|s| {
        s.set(s.get() + 1);
        s.get()
    })
}

/// Overlaps that are meant: (words, why). Each needs a reason.
const MEANT: &[(&str, &str)] = &[];

fn flatten(s: &Shape, clip: Rect, texts: &mut Vec<Piece>, bars: &mut Vec<Rect>) {
    match s {
        Shape::Vec(v) => v.iter().for_each(|x| flatten(x, clip, texts, bars)),
        Shape::Text(t) => {
            for row in &t.galley.rows {
                let text: String = row.glyphs.iter().map(|g| g.chr).collect();
                if text.trim().is_empty() || t.override_text_color.is_some_and(|c| c.a() == 0) {
                    continue;
                }
                let full = row.rect.translate(t.pos.to_vec2());
                let r = full.intersect(clip);
                let ink = full.shrink2(Vec2::new(0.0, full.height() * 0.2)).intersect(clip);
                if r.width() > 0.5 && r.height() > 0.5 {
                    texts.push(Piece { text: text.trim().to_string(), rect: r, seq: next_seq(), ink });
                }
            }
        }
        Shape::Rect(r) if r.fill.a() > 0 => {
            let b = r.rect.intersect(clip);
            // a button or chip: small, solid
            let h = r.rect.height();
            let w = r.rect.width();
            if r.fill.a() >= 200 && (14.0..=72.0).contains(&h) && (10.0..=520.0).contains(&w) && b.width() > 0.5 && b.height() > 0.5 {
                let s = next_seq();
                BOXES.with(|x| x.borrow_mut().push((b, s)));
            }
            // a progress or limit bar: long and thin
            if r.rect.height() <= 6.0 && r.rect.width() >= 12.0 && b.width() > 0.5 && b.height() > 0.5 {
                bars.push(b);
            }
        }
        _ => {}
    }
}

/// Where two pieces cross by more than a hair.
fn crossings(texts: &[Piece], bars: &[Rect]) -> Vec<String> {
    let hit = |a: Rect, b: Rect| {
        let i = a.intersect(b);
        i.width() > 1.5 && i.height() > 1.5
    };
    let mut out = Vec::new();
    let meant = |t: &str| MEANT.iter().any(|(m, _)| t.contains(m));
    let boxes = BOXES.with(|b| b.borrow().clone());
    for a in texts {
        if meant(&a.text) {
            continue;
        }
        let ink = a.ink;
        if !(ink.width() > 0.5 && ink.height() > 0.5) {
            continue;
        }
        for (b, s) in &boxes {
            let i = ink.intersect(*b);
            if !(i.width() > 1.5 && i.height() > 1.5) {
                continue;
            }
            if *s > a.seq {
                out.push(format!("\u{201c}{}\u{201d} {:?} is under a button or box drawn on top of it {:?}", a.text, a.rect, b));
            } else if !b.expand(1.5).contains_rect(ink) {
                out.push(format!("\u{201c}{}\u{201d} {:?} runs across the edge of a button or box {:?}", a.text, a.rect, b));
            }
        }
    }
    for (i, a) in texts.iter().enumerate() {
        for b in &texts[i + 1..] {
            // the same words at the same place are a repaint, not two pieces
            if hit(a.rect, b.rect) && !meant(&a.text) && !meant(&b.text) && !(a.text == b.text && (a.rect.min - b.rect.min).length() < 1.0) {
                out.push(format!("\u{201c}{}\u{201d} {:?} crosses \u{201c}{}\u{201d} {:?}", a.text, a.rect, b.text, b.rect));
            }
        }
        for r in bars {
            if hit(a.rect.shrink2(Vec2::new(0.0, 2.0)), *r) {
                out.push(format!("\u{201c}{}\u{201d} {:?} is crossed by a bar {:?}", a.text, a.rect, r));
            }
        }
    }
    out
}

fn draw(ctx: &egui::Context, app: &mut crate::model::App, size: Vec2) -> Vec<String> {
    let (texts, bars) = pieces(ctx, app, size);
    crossings(&texts, &bars)
}

fn pieces(ctx: &egui::Context, app: &mut crate::model::App, size: Vec2) -> (Vec<Piece>, Vec<Rect>) {
    let mut out = None;
    for _ in 0..4 {
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, size));
        // keep the toast up while we look
        if let Some(t) = app.toast.as_mut() {
            t.1 = 0.0;
        }
        let o = ctx.run(input, |ctx| {
            crate::theme::CARDS.with(|c| c.borrow_mut().clear());
            crate::shell::shell(ctx, app)
        });
        out = Some(o);
    }
    let o = out.unwrap();
    let (mut texts, mut bars) = (Vec::new(), Vec::new());
    BOXES.with(|b| b.borrow_mut().clear());
    SEQ.with(|s| s.set(0));
    // a sheet over a dimmed window covers it on purpose: shapes come in
    // layer order, so only what is drawn after the last full-window fill
    // (the see-through dimming) is checked
    let screen = Rect::from_min_size(Pos2::ZERO, size);
    let start = o
        .shapes
        .iter()
        .rposition(|c| matches!(&c.shape, egui::Shape::Rect(r) if r.rect.contains_rect(screen) && r.fill.a() > 0 && r.fill.a() < 255))
        .unwrap_or(0);
    // the details sheet on a small window covers the chat on purpose too:
    // what was drawn before its fill, under it, isn't seen (the fill may
    // still be fading in, a few steps short of opaque)
    // so does the birds window in pictures (a window of its own on a Mac)
    let perch = ctx.memory(|m| m.area_rect(egui::Id::new("perch_picture"))).filter(|_| app.perch_picture);
    // and a small list that pops up over the page (the @ list, a menu)
    // covers what is under it the same way
    let mut covers: Vec<Rect> = crate::shell::SHEET.with(|s| s.get()).or(perch).into_iter().collect();
    ctx.memory(|m| {
        for l in m.layer_ids() {
            if l.order == egui::Order::Foreground && m.areas().is_visible(&l) {
                if let Some(r) = m.area_rect(l.id) {
                    if r.width() < screen.width() * 0.9 && !covers.contains(&r) {
                        covers.push(r);
                    }
                }
            }
        }
    });
    let covers: Vec<(Rect, usize)> = covers
        .into_iter()
        .filter_map(|r| o.shapes.iter().rposition(|c| covers_all(&c.shape, r)).map(|at| (r, at)))
        .collect();
    for (i, c) in o.shapes.iter().enumerate().skip(start) {
        let (mut t, mut b) = (Vec::new(), Vec::new());
        let had = BOXES.with(|x| x.borrow().len());
        flatten(&c.shape, c.clip_rect, &mut t, &mut b);
        for (r, at) in &covers {
            if i < *at {
                t.retain(|p: &Piece| !p.rect.intersects(*r));
                b.retain(|x: &Rect| !x.intersects(*r));
                BOXES.with(|x| {
                    let mut x = x.borrow_mut();
                    let mut k = 0;
                    x.retain(|(bx, _)| {
                        k += 1;
                        k <= had || !bx.intersects(*r)
                    });
                });
            }
        }
        texts.extend(t);
        bars.extend(b);
    }
    (texts, bars)
}

/// A solid fill under the whole of `r`, on its own or with its shadow (a
/// card with a shadow is drawn as the two together).
fn covers_all(s: &Shape, r: Rect) -> bool {
    match s {
        Shape::Vec(v) => v.iter().any(|x| covers_all(x, r)),
        Shape::Rect(x) => x.blur_width == 0.0 && x.rect.expand(1.0).contains_rect(r.shrink(1.0)) && r.expand(1.0).contains_rect(x.rect) && x.fill.a() >= 240,
        _ => false,
    }
}

/// Every problem on one screen at the three sizes.
fn check(view: &str, prep: impl Fn(&mut crate::model::App)) -> Vec<String> {
    let mut all = Vec::new();
    // the usual three, and two tall ones so long pages are seen to the end
    for size in [Vec2::new(980.0, 640.0), Vec2::new(1190.0, 780.0), Vec2::new(1300.0, 860.0), Vec2::new(1440.0, 900.0), Vec2::new(1100.0, 2200.0), Vec2::new(1440.0, 2200.0)] {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        crate::theme::allow_relayout(&ctx);
        let mut app = crate::model::App::demo();
        app.onboarded = true;
        crate::apply_view(&mut app, view);
        prep(&mut app);
        for p in draw(&ctx, &mut app, size) {
            all.push(format!("{view} at {}x{}: {p}", size.x, size.y));
        }
    }
    all
}

fn assert_clean(problems: Vec<String>) {
    assert!(problems.is_empty(), "{} overlaps:\n{}", problems.len(), problems.join("\n"));
}

#[test]
fn the_detector_sees_text_on_text_and_text_on_a_bar() {
    let p = |t: &str, x: f32| Piece { text: t.into(), rect: Rect::from_min_size(Pos2::new(x, 10.0), Vec2::new(40.0, 14.0)), seq: 1, ink: Rect::from_min_size(Pos2::new(x, 12.0), Vec2::new(40.0, 10.0)) };
    assert_eq!(crossings(&[p("paused", 0.0), p("Resume", 20.0)], &[]).len(), 1);
    assert!(crossings(&[p("paused", 0.0), p("Resume", 41.0)], &[]).is_empty());
    let bar = Rect::from_min_size(Pos2::new(10.0, 15.0), Vec2::new(60.0, 4.0));
    assert_eq!(crossings(&[p("$5.00", 0.0)], &[bar]).len(), 1);
}

#[test]
fn conversations_have_nothing_on_top_of_anything() {
    for view in ["convos", "convo-new", "convo-about"] {
        assert_clean(check(view, |_| {}));
    }
}

#[test]
fn a_paused_agents_chat_has_nothing_on_top_of_anything() {
    assert_clean(check("david-chat", |_| {}));
}

#[test]
fn the_usage_page_has_nothing_on_top_of_anything() {
    assert_clean(check("david-usage", |_| {}));
}

#[test]
fn work_rooms_schedule_library_workflows_and_settings_have_nothing_on_top_of_anything() {
    use crate::model::Tab_;
    let mut all = check("work-long", |_| {});
    for tab in [Tab_::Channels, Tab_::Projects, Tab_::Schedule, Tab_::Library, Tab_::Workflows, Tab_::Settings, Tab_::Browser] {
        all.extend(check("david-chat", move |a| a.tab = tab));
    }
    assert_clean(all);
}


#[test]
fn a_room_with_the_board_open_and_the_mention_list_has_nothing_on_top_of_anything() {
    assert_clean(check("david-room", |_| {}));
    assert_clean(check("david-room-typing", |_| {}));
}

#[test]
fn a_room_with_files_in_the_box_on_messages_and_in_the_files_panel_has_nothing_on_top_of_anything() {
    assert_clean(check("david-room-files", |_| {}));
    assert_clean(check("david-room-files-panel", |_| {}));
}

#[test]
fn markdown_marks_never_show_in_a_role_preview() {
    for view in ["david-chat", "david-usage"] {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = crate::model::App::demo();
        app.onboarded = true;
        crate::apply_view(&mut app, view);
        let (texts, _) = pieces(&ctx, &mut app, Vec2::new(1440.0, 2200.0));
        let shown: Vec<&str> = texts.iter().map(|p| p.text.as_str()).filter(|t| t.contains("Chair of Chess")).collect();
        // the agent's room shows it under the name; Usage shows it on hover only
        assert!(view != "david-chat" || !shown.is_empty(), "{view}: the role is drawn: {shown:?}");
        for t in shown {
            assert!(!t.contains("**"), "{view}: {t}");
        }
    }
}

#[test]
#[ignore]
fn real_openrouter_prices() {
    let body = std::fs::read_to_string(std::env::var("RR_BODY").unwrap()).unwrap();
    let list = crate::catalog::parse_models(&body).unwrap();
    // made-up token counts for seven listed models: input, cached, cache_write, output
    let rows = [("moonshotai/kimi-k3.1-pro", 40_000, 80_000, 0, 2_000), ("google/gemini-4-argon", 100_000, 50_000, 0, 2_500), ("minimax/minimax-m3.1-flash", 60_000, 120_000, 0, 5_000), ("deepseek/deepseek-v4.1-flash-1017", 90_000, 400_000, 0, 8_000), ("qwen/qwen4-max", 100, 100_000, 100_000, 6_000), ("liquid/lfm-3-1.7b", 100_000, 50_000, 0, 3_000), ("meta/muse-ember-1.1:free", 50_000, 50_000, 0, 3_000)];
    for (m, i, c, w, o) in rows {
        let p = list.iter().find(|x| x.id == m).and_then(|x| x.price);
        let s = crate::engines::Spend { model: m.into(), input: i, cached: c, cache_write: w, output: o, cost_usd: None };
        println!("PRICE {m}: {}", p.map(|p| format!("${:.4}", p.cost(&s))).unwrap_or("no price: limit counts tokens".into()));
    }
}

/// One screen at a text size and a zoom, at the given window sizes (in
/// pixels: the app gets window / zoom points, as on a real Mac).
fn check_scaled(view: &str, text: u32, zoom: f32, windows: &[Vec2], prep: impl Fn(&mut crate::model::App)) -> Vec<String> {
    let mut all = Vec::new();
    for win in windows {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        crate::theme::allow_relayout(&ctx);
        crate::theme::set_text_scale(&ctx, text);
        let mut app = crate::model::App::demo();
        app.onboarded = true;
        crate::apply_view(&mut app, view);
        prep(&mut app);
        let pts = *win / zoom;
        for p in draw(&ctx, &mut app, pts) {
            all.push(format!("{view} text {text}% zoom {}% window {}x{}: {p}", (zoom * 100.0) as i32, win.x, win.y));
        }
        crate::theme::set_text_scale(&ctx, 100);
    }
    all
}

const SCALED_VIEWS: &[(&str, Option<crate::model::Tab_>)] = &[
    ("david-chat", None),
    ("convos", None),
    ("convo-about", None),
    ("david-room-files", None),
    ("david-room-files-panel", None),
    ("david-room-at", None),
    ("david-usage", None),
    ("david-chat", Some(crate::model::Tab_::Tasks)),
    ("david-chat", Some(crate::model::Tab_::Schedule)),
    ("david-chat", Some(crate::model::Tab_::Library)),
    ("david-chat", Some(crate::model::Tab_::Workflows)),
    ("david-chat", Some(crate::model::Tab_::Settings)),
    ("david-chat", Some(crate::model::Tab_::Browser)),
    // the first run: welcome sheet, the flock's first room and chat, builder
    ("clean-onboarding", None),
    ("clean-flock-room", None),
    ("clean-flock-chat", None),
    ("clean-builder-new", None),
    // empty pages that teach
    ("clean-channels", None),
    ("clean-usage", None),
    ("clean-schedule", None),
    ("clean-workflows", None),
    ("clean-tasks", None),
    // the Roost card, and search across every chat and room
    ("share-card", None),
    ("find", None),
    // what a run changed: the card, and the review sheet
    ("changes", None),
    ("changes-up", None),
    ("changes-secondop", None),
    ("changes-review", None),
    // cost per room
    ("room-cost", None),
    ("usage-rooms", None),
    ("settings-mac", None),
    ("connectors", None),
    ("addons", None),
    ("addon-send-chat", None),
    ("stuck", None),
    ("limit-wait", None),
    ("voice", None),
    ("gallery", None),
    ("gallery-setup", None),
    ("gallery-made", None),
    ("voice-edit", None),
    ("voice-draft", None),
    ("voice-ask", None),
    ("stuck-home", None),
    ("pages", None),
    ("page-morning", None),
    ("page-tracker", None),
    ("page-week", None),
    ("page-edit", None),
    ("page-button", None),
    ("page-home", None),
    ("teach-setup", None),
    ("teach-recording", None),
    ("teach-review", None),
    ("teach-draft", None),
    ("teach-tried", None),
    ("library-rookery-skills", None),
    ("library-checked", None),
    ("library-checked-open", None),
    ("library-files", None),
    ("connectors", None),
    ("skill-check", None),
    ("routine-mail", None),
    ("routine-webhook", None),
    ("routine-folder", None),
    ("help", None),
    ("templates", None),
    ("details-open", None),
    ("help-search", None),
    ("shared-notes", None),
    // added 2026-12-23
    ("nightshift-setup", None),
    ("nightshift-plan", None),
    ("nightshift-run", None),
    ("nightshift-report", None),
    ("changes-secondop", None),
    ("edit-secondop", None),
    ("edit-backups", None),
    ("perch", None),
    // added 2026-12-25: workflows, second stage
    ("workflows-loop", None),
    ("workflows-each-stopped", None),
    ("workflows-versions", None),
    ("workflows-import", None),
    ("routine-room", None),
    ("routine-github", None),
    ("browser-watch", None),
    ("browser-human", None),
    ("settings-doctor", None),
    ("room-discuss", None),
    ("library-tables", None),
    ("delete", None),
    // added 2026-12-29: projects
    ("projects", None),
    ("project-new-pick", None),
    ("project-plan", None),
    ("project-plan-team", None),
    ("project-plan-tools", None),
    ("project-plan-tools-no", None),
    ("project-no-commands", None),
    ("project-plan-fit", None),
    ("project-look-tell", None),
    ("project-signin", None),
    ("project-signin-missed", None),
    ("project-ahead", None),
    ("project-dash-folder-no", None),
    ("project-dash", None),
    ("project-dash-work", None),
    ("project-dash-folder", None),
    ("project-proof", None),
    ("project-finished", None),
];

/// The screens added on 2026-12-23.
const NEW_SCREENS: &[&str] = &["nightshift-setup", "nightshift-plan", "nightshift-run", "nightshift-report", "changes-secondop", "edit-secondop", "edit-backups", "perch", "browser-watch", "browser-human", "settings-doctor", "room-discuss", "library-tables", "delete"];

#[test]
fn the_night_shift_second_opinions_birds_browser_doctor_discussion_and_tables_have_nothing_on_top_of_anything() {
    let mut all = Vec::new();
    for v in NEW_SCREENS {
        all.extend(check(v, |_| {}));
    }
    assert_clean(all);
}

#[test]
fn projects_have_nothing_on_top_of_anything() {
    let mut all = Vec::new();
    for v in crate::projects_demo::VIEWS {
        all.extend(check(v, |_| {}));
    }
    assert_clean(all);
}

/// A side thread's long title ends in "…" before its message count (it
/// used to run into it).
#[test]
fn side_threads_have_nothing_on_top_of_anything() {
    assert_clean(check("threads", |_| {}));
}

// ------------------------------------------------------------ floating panels

/// Every floating panel (a question, a sheet, a window) that isn't a
/// see-through backdrop has a solid fill under the whole of it, so what it
/// says never sits on the page behind.
fn floating_without_a_fill(view: &str, prep: impl Fn(&mut crate::model::App)) -> Vec<String> {
    let mut out = Vec::new();
    for size in [Vec2::new(980.0, 640.0), Vec2::new(1190.0, 780.0)] {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        crate::theme::allow_relayout(&ctx);
        let mut app = crate::model::App::demo();
        app.onboarded = true;
        crate::apply_view(&mut app, view);
        prep(&mut app);
        let mut last = None;
        for f in 0..8 {
            let mut input = egui::RawInput::default();
            input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, size));
            // time moves on, so fade-ins finish
            input.time = Some(f as f64 * 0.25);
            last = Some(ctx.run(input, |ctx| crate::shell::shell(ctx, &mut app)));
        }
        let o = last.unwrap();
        fn solid(s: &Shape, out: &mut Vec<Rect>) {
            match s {
                Shape::Vec(v) => v.iter().for_each(|x| solid(x, out)),
                Shape::Rect(r) if r.fill.a() >= 240 => out.push(r.rect),
                _ => {}
            }
        }
        let mut fills = Vec::new();
        for c in &o.shapes {
            solid(&c.shape, &mut fills);
        }
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        let layers = ctx.memory(|m| m.areas().visible_layer_ids());
        for l in layers {
            if !matches!(l.order, egui::Order::Middle | egui::Order::Foreground) {
                continue;
            }
            let Some(r) = ctx.memory(|m| m.area_rect(l.id)) else { continue };
            // a backdrop that dims the window is see-through on purpose;
            // tiny areas are marks, not panels
            if r.expand(2.0).contains_rect(screen) || r.width() < 60.0 || r.height() < 40.0 {
                continue;
            }
            let covered = fills.iter().any(|f| f.expand(1.0).contains_rect(r.shrink(3.0)) && r.expand(3.0).contains_rect(*f));
            if !covered {
                out.push(format!("{view} at {}x{}: a floating panel at {r:?} has no solid fill under it", size.x, size.y));
            }
        }
    }
    out
}

#[test]
fn every_floating_question_sheet_and_window_sits_on_a_solid_surface() {
    let mut all = Vec::new();
    for v in crate::a11y_tests::SCREENS {
        all.extend(floating_without_a_fill(v, |_| {}));
    }
    // the Diagnostics window
    all.extend(floating_without_a_fill("david-chat", |a| a.show_diag = true));
    // "Clear sign-ins?" on the Browser page
    all.extend(floating_without_a_fill("browser-watch", |a| a.browser_clear = a.agents.first().map(|x| x.id)));
    assert!(all.is_empty(), "{}", all.join("\n"));
}


fn scaled(text: u32, zoom: f32, windows: &[Vec2]) -> Vec<String> {
    let mut all = Vec::new();
    for (view, tab) in SCALED_VIEWS {
        let t = *tab;
        all.extend(check_scaled(view, text, zoom, windows, move |a| {
            if let Some(t) = t {
                a.tab = t;
            }
        }));
    }
    all
}

#[test]
fn every_screen_at_the_largest_text_size_has_nothing_on_top_of_anything() {
    assert_clean(scaled(140, 1.0, &[Vec2::new(980.0, 640.0), Vec2::new(1190.0, 780.0), Vec2::new(1440.0, 900.0)]));
}

#[test]
fn every_screen_zoomed_to_150_and_200_on_a_small_window_has_nothing_on_top_of_anything() {
    // the smallest window Rookery allows at each zoom, and a 13-inch
    // laptop's whole screen
    let mut all = scaled(100, 1.5, &[crate::sizes::min_window(1.5), Vec2::new(1440.0, 900.0)]);
    all.extend(scaled(100, 2.0, &[crate::sizes::min_window(2.0), Vec2::new(1440.0, 900.0)]));
    all.extend(scaled(140, 1.25, &[crate::sizes::min_window(1.25), Vec2::new(1440.0, 900.0)]));
    assert_clean(all);
}

// ------------------------------------------------------------------ the message box

fn spot(name: &str) -> Option<Rect> {
    crate::work::SPOTS.with(|s| s.borrow().iter().rev().find(|(n, _)| n == name).map(|(_, r)| *r))
}

fn box_frames(ctx: &egui::Context, app: &mut crate::model::App, size: Vec2, events: Vec<egui::Event>) {
    let mut events = Some(events);
    for _ in 0..5 {
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, size));
        input.events = events.take().unwrap_or_default();
        crate::work::SPOTS.with(|s| s.borrow_mut().clear());
        let _ = ctx.run(input, |ctx| crate::shell::shell(ctx, app));
    }
}

fn full_box(view: &str) -> (egui::Context, crate::model::App) {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    crate::theme::allow_relayout(&ctx);
    let mut app = crate::model::App::demo();
    app.onboarded = true;
    crate::apply_view(&mut app, view);
    (ctx, app)
}

#[test]
fn a_full_message_box_keeps_send_the_mic_and_the_paperclip_in_sight_and_clear_of_the_field() {
    // 3,000 letters, a 300-letter URL with no spaces and 20 new lines
    let mut problems = Vec::new();
    // rooms with the board shut and open (on a small window the board
    // takes the room's place, so it's open only where both show)
    for (view, board) in [("david-room+long", false), ("david-room+long", true), ("david-chat+long", false), ("david-room+long+text140", false), ("david-room+long+text140", true), ("david-chat+long+text140", false)] {
        for size in [Vec2::new(980.0, 640.0), Vec2::new(1300.0, 860.0), Vec2::new(1440.0, 900.0)] {
            if board && size.x < 1150.0 {
                continue;
            }
            let (ctx, mut app) = full_box(view);
            if view.starts_with("david-room") {
                app.board_open = board;
            }
            box_frames(&ctx, &mut app, size, vec![]);
            let screen = Rect::from_min_size(Pos2::ZERO, size);
            let Some(field) = spot("composer-field") else {
                problems.push(format!("{view} at {size:?}: no field"));
                continue;
            };
            if !screen.contains_rect(field) {
                problems.push(format!("{view} at {size:?}: the field {field:?} runs out of the window"));
            }
            if field.height() > 0.6 * size.y {
                problems.push(format!("{view} at {size:?}: the field {field:?} grew past its cap"));
            }
            for b in ["composer-send", "composer-mic", "composer-clip"] {
                match spot(b) {
                    None => problems.push(format!("{view} at {size:?}: no {b}")),
                    Some(r) => {
                        if !screen.contains_rect(r) {
                            problems.push(format!("{view} at {size:?}: {b} {r:?} is outside the window"));
                        }
                        // the ring is drawn inside the field, so the field's rect is the bound
                        if r.intersects(field) {
                            problems.push(format!("{view} at {size:?}: {b} {r:?} is under the field {field:?}"));
                        }
                    }
                }
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn clicking_send_on_a_full_message_box_sends_it() {
    for view in ["david-room+long", "david-chat+long"] {
        let size = Vec2::new(1300.0, 860.0);
        let (ctx, mut app) = full_box(view);
        if view.starts_with("david-room") {
            app.board_open = false;
        }
        box_frames(&ctx, &mut app, size, vec![]);
        let send = spot("composer-send").expect("a Send button").center();
        let press = |pressed| egui::Event::PointerButton { pos: send, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        box_frames(&ctx, &mut app, size, vec![egui::Event::PointerMoved(send)]);
        box_frames(&ctx, &mut app, size, vec![press(true)]);
        box_frames(&ctx, &mut app, size, vec![press(false)]);
        let left = if view.starts_with("david-room") { app.channel_composer.clone() } else { app.agents[app.selected].draft.clone() };
        let err = app.room_send_error.clone().map(|(_, e)| e);
        assert!(left.is_empty(), "{view}: the box still holds {} letters after Send (error: {err:?})", left.len());
    }
}

// ------------------------------------------------------------ notes that matter

/// A note the person must read (here: an agent given a new id, so it lost
/// its saved logins) is shown in full and stays until dismissed: ten
/// seconds later every word of it is still on screen, nothing on top.
#[test]
fn an_important_note_stays_in_full_until_it_is_dismissed() {
    let mut app = crate::model::App::demo();
    app.onboarded = true;
    let shared = app.agents[0].id;
    app.agents[1].id = shared;
    let json = crate::persist::snapshot_json(&app);
    let mut back = crate::model::App::demo();
    back.onboarded = true;
    crate::persist::apply_json(&mut back, &json);
    back.selected = 0;
    let note = back.agents[1].messages.iter().rev().find(|m| m.text.contains("new id")).map(|m| m.text.clone()).expect("a note in its chat");
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    crate::theme::allow_relayout(&ctx);
    for size in [Vec2::new(980.0, 640.0), Vec2::new(1440.0, 900.0)] {
        for _ in 0..20 {
            back.tick_time(0.5);
            let _ = pieces(&ctx, &mut back, size);
        }
        let (texts, bars) = pieces(&ctx, &mut back, size);
        let shown: String = texts.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join(" ");
        let missing: Vec<&str> = note.split_whitespace().filter(|w| !shown.contains(w)).collect();
        assert!(missing.is_empty(), "at {size:?}, ten seconds on, these words of the note aren't shown: {missing:?}");
        assert_clean(crossings(&texts, &bars));
    }
}

// ------------------------------------------------------------------ cut text

/// Text that runs past the side of the area it is drawn in (a page, a
/// panel, a sheet, the window) and so is cut off without "…".
fn cut_text(ctx: &egui::Context, app: &mut crate::model::App, size: Vec2) -> Vec<String> {
    cut_in(ctx, size, &mut |ctx| {
        if let Some(t) = app.toast.as_mut() {
            t.1 = 0.0;
        }
        crate::theme::CARDS.with(|c| c.borrow_mut().clear());
        crate::workflows::PANNED.with(|c| c.borrow_mut().clear());
        crate::shell::shell(ctx, app)
    })
}

fn cut_in(ctx: &egui::Context, size: Vec2, frame: &mut dyn FnMut(&egui::Context)) -> Vec<String> {
    let mut out = None;
    for _ in 0..4 {
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, size));
        out = Some(ctx.run(input, |ctx| frame(ctx)));
    }
    let screen = Rect::from_min_size(Pos2::ZERO, size);
    fn walk(s: &Shape, clip: Rect, screen: Rect, found: &mut Vec<String>) {
        match s {
            Shape::Vec(v) => v.iter().for_each(|x| walk(x, clip, screen, found)),
            Shape::Text(t) => {
                // code in a diff scrolls sideways on purpose
                if t.galley.job.sections.iter().all(|s| s.format.font_id.family == egui::FontFamily::Monospace) && t.galley.rows.len() == 1 && t.galley.job.text.starts_with(['+', '-', ' ', '\u{2212}']) {
                    return;
                }
                for row in &t.galley.rows {
                    let text: String = row.glyphs.iter().map(|g| g.chr).collect();
                    if text.trim().is_empty() || t.override_text_color.is_some_and(|c| c.a() == 0) {
                        continue;
                    }
                    let r = row.rect.translate(t.pos.to_vec2());
                    let area = clip.intersect(screen);
                    // only rows that are on screen top to bottom (a scrolled
                    // page cuts rows at its top and bottom on purpose)
                    if r.bottom() <= area.top() + 1.0 || r.top() >= area.bottom() - 1.0 {
                        continue;
                    }
                    // wholly outside its area left or right: not seen at all
                    if r.right() <= area.left() + 1.0 || r.left() >= area.right() - 1.0 {
                        continue;
                    }
                    if r.right() > area.right() + 1.5 || r.left() < area.left() - 1.5 {
                        found.push(format!("\u{201c}{}\u{201d} {:?} runs past {:?}", text.trim(), r, area));
                    }
                }
            }
            // a button, a chip, a row's background or a picture: cut at the
            // side is as wrong as cut text (an icon sits on its button, so a
            // cut icon means a cut button). Fills as wide as their area or
            // wider (a page's or panel's background) are meant to run on.
            Shape::Rect(_) | Shape::Mesh(_) => {
                let r = s.visual_bounding_rect();
                let area = clip.intersect(screen);
                if !r.is_positive() || r.width() >= area.width() - 2.0 {
                    return;
                }
                // the painted scenes (the house, birds walking out of view)
                // are untextured meshes, cut by their frame on purpose
                if matches!(s, Shape::Mesh(m) if m.texture_id == egui::TextureId::default()) {
                    return;
                }
                if r.bottom() <= area.top() + 1.0 || r.top() >= area.bottom() - 1.0 || r.right() <= area.left() + 1.0 || r.left() >= area.right() - 1.0 {
                    return;
                }
                // a stroke's own width may lean a point or two over
                if r.right() > area.right() + 3.0 || r.left() < area.left() - 3.0 {
                    let kind = if matches!(s, Shape::Rect(_)) { "a button, chip or row box" } else { "a picture" };
                    found.push(format!("{kind} {r:?} runs past {area:?}"));
                }
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    // the workflow canvas pans: a step past its edge is out of view on purpose
    let panned = crate::workflows::PANNED.with(|p| p.borrow().clone());
    for c in &out.unwrap().shapes {
        if panned.contains(&c.clip_rect) {
            continue;
        }
        walk(&c.shape, c.clip_rect, screen, &mut found);
    }
    found.sort();
    found.dedup();
    found
}

/// Every Library tab, then every screen the overlap tests know.
fn cut_views() -> Vec<(&'static str, Option<crate::model::Tab_>)> {
    let mut v: Vec<(&str, Option<crate::model::Tab_>)> = vec![("library", None), ("library-files", None), ("library-tables", None), ("connectors", None), ("library-backups", None), ("david-chat", Some(crate::model::Tab_::Browser))];
    v.extend(SCALED_VIEWS.iter().copied());
    v
}

fn cut_at(text: u32) -> Vec<String> {
    // the smallest window, the one in David's picture, a laptop, a full
    // HD screen, and a tall narrow window
    let windows = [Vec2::new(980.0, 640.0), Vec2::new(1183.0, 784.0), Vec2::new(1440.0, 900.0), Vec2::new(1920.0, 1080.0), Vec2::new(980.0, 1400.0)];
    let mut all = Vec::new();
    for (view, tab) in cut_views() {
        for win in windows {
            let ctx = egui::Context::default();
            crate::theme::install_fonts(&ctx);
            crate::theme::allow_relayout(&ctx);
            crate::theme::set_text_scale(&ctx, text);
            let mut app = crate::model::App::demo();
            app.onboarded = true;
            crate::apply_view(&mut app, view);
            if let Some(t) = tab {
                app.tab = t;
            }
            for p in cut_text(&ctx, &mut app, win) {
                all.push(format!("{view}{} text {text}% {}x{}: {p}", if tab.is_some() { " (other tab)" } else { "" }, win.x, win.y));
            }
            crate::theme::set_text_scale(&ctx, 100);
        }
    }
    all
}

#[test]
fn the_detector_sees_text_and_buttons_cut_at_the_side() {
    // the bug in David's picture: a row whose right side doesn't wrap
    let ctx = egui::Context::default();
    let row = |wrap: bool| {
        move |ctx: &egui::Context| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Restore a backup");
                    let l = egui::Label::new("23 Dec 2026, 16:09 (before format change) and more words after it");
                    ui.add(if wrap { l.wrap() } else { l });
                });
            });
        }
    };
    let found = cut_in(&ctx, Vec2::new(300.0, 200.0), &mut row(false));
    assert!(found.iter().any(|f| f.contains("before format change")), "{found:?}");
    let ctx = egui::Context::default();
    assert!(cut_in(&ctx, Vec2::new(300.0, 200.0), &mut row(true)).is_empty());
    // and the buttons in that picture, pushed off the side
    let ctx = egui::Context::default();
    let found = cut_in(&ctx, Vec2::new(300.0, 200.0), &mut |ctx: &egui::Context| {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(200.0);
                let _ = ui.button("Import workspace");
            });
        });
    });
    assert!(found.iter().any(|f| f.starts_with("a button")), "{found:?}");
}

#[test]
fn nothing_is_cut_at_the_side_at_100_percent_text() {
    let all = cut_at(100);
    assert!(all.is_empty(), "{} cut:\n{}", all.len(), all.join("\n"));
}

#[test]
fn nothing_is_cut_at_the_side_at_125_percent_text() {
    let all = cut_at(125);
    assert!(all.is_empty(), "{} cut:\n{}", all.len(), all.join("\n"));
}

#[test]
fn nothing_is_cut_at_the_side_at_150_percent_text() {
    let all = cut_at(150);
    assert!(all.is_empty(), "{} cut:\n{}", all.len(), all.join("\n"));
}


/// The send card with a long list of recipients, a long subject and a long
/// body: at 5 window sizes and 3 text sizes, in Day and in Evening, nothing
/// sits on anything, nothing is cut at the side, and every recipient, the
/// whole subject and the body's last line can be read.
#[test]
fn the_send_card_with_long_recipients_subject_and_body_fits_everywhere_day_and_evening() {
    let windows = [Vec2::new(980.0, 640.0), Vec2::new(1183.0, 784.0), Vec2::new(1440.0, 900.0), Vec2::new(1920.0, 1080.0), Vec2::new(980.0, 1400.0)];
    let mut all = Vec::new();
    for dark in [false, true] {
        crate::theme::in_mode(dark, || {
            for text in [100, 125, 150] {
                for win in windows {
                    let mode = if dark { "evening" } else { "day" };
                    let fresh = || {
                        let ctx = egui::Context::default();
                        crate::theme::install_fonts(&ctx);
                        crate::theme::allow_relayout(&ctx);
                        crate::theme::set_text_scale(&ctx, text);
                        let mut app = crate::model::App::demo();
                        app.onboarded = true;
                        crate::apply_view(&mut app, "addon-send-long");
                        (ctx, app)
                    };
                    let (ctx, mut app) = fresh();
                    for p in draw(&ctx, &mut app, win) {
                        all.push(format!("{mode} text {text}% {}x{}: {p}", win.x, win.y));
                    }
                    let (ctx, mut app) = fresh();
                    for p in cut_text(&ctx, &mut app, win) {
                        all.push(format!("{mode} text {text}% {}x{}: cut: {p}", win.x, win.y));
                    }
                    // what the person approves is all there to read
                    let (ctx, mut app) = fresh();
                    let (texts, _) = pieces(&ctx, &mut app, win);
                    let words: String = texts.iter().map(|t| t.text.as_str()).collect::<Vec<_>>().join(" ");
                    // the count always shows beside the buttons; the whole list
                    // and subject too, except where the chat is shorter than
                    // they are (125% text and up in the smallest window), where the
                    // chat scrolls up to them
                    let tiny = text >= 125 && win.y < 700.0;
                    for must in ["Goes to 13 addresses.", "Allow once", "person.number9.with-a-long-name", "copy4@example.org", "SUBJECT-END"] {
                        if tiny && !must.starts_with("Goes") && must != "Allow once" {
                            continue;
                        }
                        if !words.contains(must) {
                            all.push(format!("{mode} text {text}% {}x{}: can't read {must}", win.x, win.y));
                        }
                    }
                    crate::theme::set_text_scale(&ctx, 100);
                }
            }
        });
    }
    assert!(all.is_empty(), "{} problems:\n{}", all.len(), all.join("\n"));
}


/// An installed skill whose check found something says so in words that
/// fit (not "Don't add"), as a link no taller than the words beside it, so
/// its row and its neighbour's line up; the check opened says plainly that
/// agents can still use it.
#[test]
fn a_flagged_installed_skill_lines_up_with_its_neighbour_and_says_what_to_do() {
    for (w, t) in [(Vec2::new(1170.0, 780.0), 100), (Vec2::new(1440.0, 900.0), 125), (Vec2::new(1920.0, 1080.0), 150)] {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        crate::theme::allow_relayout(&ctx);
        crate::theme::set_text_scale(&ctx, t);
        let mut app = crate::model::App::demo();
        app.onboarded = true;
        crate::apply_view(&mut app, "library-checked");
        let (texts, _) = pieces(&ctx, &mut app, w);
        let y = |start: &str| texts.iter().find(|p| p.text.starts_with(start)).map(|p| p.rect.top()).unwrap_or_else(|| panic!("no {start} at {w:?}"));
        assert!(texts.iter().any(|p| p.text == "Look at this: 1 risky line"), "{w:?}");
        assert!(!texts.iter().any(|p| p.text == "Don't add"));
        assert!((y("Turn the week") - y("Review a pull")).abs() < 0.5, "descriptions line up at {w:?} {t}%");
        assert!((y("Changelog") - y("Code review")).abs() < 0.5);
        let mut app = crate::model::App::demo();
        app.onboarded = true;
        crate::apply_view(&mut app, "library-checked-open");
        let (texts, _) = pieces(&ctx, &mut app, w);
        let all: String = texts.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join(" ");
        assert!(all.contains("your agents can still use it"), "{all}");
        assert!(all.contains("| bash"), "the line is quoted");
        assert!(!all.contains("Don't add"), "already installed: not \"don't add\"");
        crate::theme::set_text_scale(&ctx, 100);
    }
}

// ------------------------------------------------------------ with hover, day and evening

/// The answers in an agent's chat and a room with every action under them.
const ANSWER_VIEWS: &[&str] = &["answers", "answers-why", "answers-checked", "answers-failed", "answers-room", "david-chat"];

/// Every screen the layout tests know, and the answers, with what shows on
/// hover drawn as if pointed at, at five windows, at one text size, in day
/// or evening.
fn hovered(text: u32, eve: bool) -> Vec<String> {
    let windows = [Vec2::new(980.0, 640.0), Vec2::new(1183.0, 784.0), Vec2::new(1440.0, 900.0), Vec2::new(1920.0, 1080.0), Vec2::new(980.0, 1400.0)];
    let mut views: Vec<(String, Option<crate::model::Tab_>)> = ANSWER_VIEWS.iter().map(|v| (v.to_string(), None)).collect();
    views.extend(SCALED_VIEWS.iter().map(|(v, t)| (v.to_string(), *t)));
    let mut all = Vec::new();
    for (view, tab) in views {
        let v = format!("{view}+hover{}", if eve { "+eve" } else { "" });
        all.extend(check_scaled(&v, text, 1.0, &windows, move |a| {
            if let Some(t) = tab {
                a.tab = t;
            }
        }));
    }
    all.sort();
    all.dedup();
    all
}

#[test]
fn the_detector_sees_text_under_or_across_a_button() {
    let p = |seq: usize, x: f32| Piece { text: "Turn this into a skill".into(), rect: Rect::from_min_size(Pos2::new(x, 10.0), Vec2::new(120.0, 16.0)), seq, ink: Rect::from_min_size(Pos2::new(x, 13.0), Vec2::new(120.0, 10.0)) };
    BOXES.with(|b| *b.borrow_mut() = vec![(Rect::from_min_size(Pos2::new(100.0, 8.0), Vec2::new(60.0, 22.0)), 5)]);
    assert_eq!(crossings(&[p(1, 60.0)], &[]).len(), 1, "a box drawn on top");
    assert_eq!(crossings(&[p(9, 60.0)], &[]).len(), 1, "words across its edge");
    BOXES.with(|b| *b.borrow_mut() = vec![(Rect::from_min_size(Pos2::new(50.0, 8.0), Vec2::new(200.0, 22.0)), 5)]);
    assert!(crossings(&[p(9, 60.0)], &[]).is_empty(), "words on their own button");
    BOXES.with(|b| b.borrow_mut().clear());
}

#[test]
fn hovered_answers_and_every_screen_at_100_percent_text_by_day_have_nothing_on_top_of_anything() {
    assert_clean(hovered(100, false));
}

#[test]
fn hovered_answers_and_every_screen_at_100_percent_text_in_the_evening_have_nothing_on_top_of_anything() {
    assert_clean(hovered(100, true));
}

#[test]
fn hovered_answers_and_every_screen_at_125_percent_text_by_day_have_nothing_on_top_of_anything() {
    assert_clean(hovered(125, false));
}

#[test]
fn hovered_answers_and_every_screen_at_125_percent_text_in_the_evening_have_nothing_on_top_of_anything() {
    assert_clean(hovered(125, true));
}

#[test]
fn hovered_answers_and_every_screen_at_150_percent_text_by_day_have_nothing_on_top_of_anything() {
    assert_clean(hovered(150, false));
}

#[test]
fn hovered_answers_and_every_screen_at_150_percent_text_in_the_evening_have_nothing_on_top_of_anything() {
    assert_clean(hovered(150, true));
}
