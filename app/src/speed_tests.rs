//! Long rooms and chats stay quick: only what's in sight is drawn, while
//! scroll-to-bottom, jumping to a message and a growing answer still work.

use egui::{Pos2, Rect, Vec2};

fn app_with(view: &str) -> (egui::Context, crate::model::App) {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    crate::theme::allow_relayout(&ctx);
    let mut app = crate::model::App::demo();
    app.onboarded = true;
    crate::apply_view(&mut app, view);
    (ctx, app)
}

fn long_room(n: usize) -> (egui::Context, crate::model::App) {
    let (ctx, mut app) = app_with("david-room");
    let ci = app.selected_channel;
    let base = app.channels[ci].messages[0].clone();
    for k in 0..n {
        let mut m = base.clone();
        m.id = 100_000 + k as u64;
        m.speaker = if k % 2 == 0 { crate::model::Speaker::Me } else { crate::model::Speaker::Peer };
        m.who = if k % 2 == 0 { "You".into() } else { "Lark Chair of chess".into() };
        m.text = format!("Message {k}: **Lead with the mug**, then the tote. A longer line so it wraps across the column like a real answer does, with a list:\n- one\n- two");
        app.channels[ci].messages.push(m);
    }
    (ctx, app)
}

fn long_chat(n: usize) -> (egui::Context, crate::model::App) {
    let (ctx, mut app) = app_with("david-chat");
    let ai = app.selected;
    let base = app.agents[ai].messages.iter().find(|m| m.kind == crate::model::MsgKind::Text).cloned().expect("a text message");
    for k in 0..n {
        let mut m = base.clone();
        m.id = 200_000 + k as u64;
        m.text = format!("Answer {k}: **Lead with the mug**, then the tote. A longer line so it wraps across the column like a real answer does, with a list:\n- one\n- two");
        app.agents[ai].messages.push(m);
    }
    (ctx, app)
}

fn run(ctx: &egui::Context, app: &mut crate::model::App) -> egui::FullOutput {
    let mut input = egui::RawInput::default();
    input.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0)));
    ctx.run(input, |ctx| crate::shell::shell(ctx, app))
}

/// This thread's own working time, in ms: the whole suite runs side by
/// side, and the wall clock would count time spent waiting for a core.
fn cpu_ms() -> f64 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) };
    ts.tv_sec as f64 * 1000.0 + ts.tv_nsec as f64 / 1_000_000.0
}

/// The quickest of three median runs: other tests share the cores, and a
/// busy moment shouldn't read as a slow screen.
fn median_ms(ctx: &egui::Context, app: &mut crate::model::App) -> f64 {
    (0..3).map(|_| one_median_ms(ctx, app)).fold(f64::INFINITY, f64::min)
}

fn one_median_ms(ctx: &egui::Context, app: &mut crate::model::App) -> f64 {
    let mut times = Vec::new();
    for f in 0..40 {
        let t = cpu_ms();
        let _ = run(ctx, app);
        if f >= 8 {
            times.push(cpu_ms() - t);
        }
    }
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    times[times.len() / 2]
}

fn texts(o: &egui::FullOutput) -> Vec<String> {
    fn walk(s: &egui::Shape, out: &mut Vec<String>) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|x| walk(x, out)),
            egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
            _ => {}
        }
    }
    let mut out = Vec::new();
    o.shapes.iter().for_each(|c| walk(&c.shape, &mut out));
    out
}

#[test]
fn a_room_with_2000_messages_draws_in_a_few_milliseconds() {
    let (ctx, mut app) = long_room(2000);
    let ms = median_ms(&ctx, &mut app);
    eprintln!("room with 2000 messages: median {ms:.2} ms a frame");
    // the target is 4 ms on this Mac; the bar is looser for busy test runs
    assert!(ms < 8.0, "{ms:.1} ms a frame");
}

#[test]
fn a_chat_with_2000_messages_draws_in_a_few_milliseconds() {
    let (ctx, mut app) = long_chat(2000);
    let ms = median_ms(&ctx, &mut app);
    eprintln!("chat with 2000 messages: median {ms:.2} ms a frame");
    assert!(ms < 8.0, "{ms:.1} ms a frame");
}

#[test]
fn a_long_room_opens_at_the_newest_message_and_a_new_one_shows() {
    let (ctx, mut app) = long_room(600);
    for _ in 0..6 {
        run(&ctx, &mut app);
    }
    let shown = texts(&run(&ctx, &mut app)).join("\n");
    assert!(shown.contains("Message 599"), "the newest message is in sight");
    assert!(!shown.contains("Message 10:"), "old messages are not drawn");
    // a new message arrives and is in sight
    let ci = app.selected_channel;
    let mut m = app.channels[ci].messages.last().unwrap().clone();
    m.id = 999_999;
    m.text = "The very latest answer".into();
    app.channels[ci].messages.push(m);
    for _ in 0..6 {
        run(&ctx, &mut app);
    }
    assert!(texts(&run(&ctx, &mut app)).join("\n").contains("The very latest answer"));
}

#[test]
fn jumping_to_an_old_message_brings_it_into_sight() {
    let (ctx, mut app) = long_room(600);
    for _ in 0..6 {
        run(&ctx, &mut app);
    }
    app.board_ui.jump_to = Some(100_020);
    for _ in 0..40 {
        run(&ctx, &mut app);
    }
    let o = run(&ctx, &mut app);
    assert!(texts(&o).join("\n").contains("Message 20:"), "the old message is drawn");
}

#[test]
fn a_growing_answer_at_the_bottom_is_measured_again() {
    let (ctx, mut app) = long_chat(400);
    for _ in 0..6 {
        run(&ctx, &mut app);
    }
    let ai = app.selected;
    let last = app.agents[ai].messages.len() - 1;
    app.agents[ai].messages[last].text.push_str("\n\nAnd one more paragraph that streamed in, ending with the word PELICAN.");
    for _ in 0..6 {
        run(&ctx, &mut app);
    }
    assert!(texts(&run(&ctx, &mut app)).join("\n").contains("PELICAN"));
}

/// A heavy workspace on every main screen: 30 agents with 2,000 messages
/// each, a room with 10,000, and full spend books. Prints each screen's
/// frame time. Run by hand: cargo test --release measure_every_screen -- --ignored --nocapture
#[test]
#[ignore]
fn measure_every_screen_with_a_heavy_workspace() {
    for view in ["david-chat", "david-room", "david-usage", "work", "library", "workflows", "settings", "schedule-demo"] {
        let (ctx, mut app) = heavy(view);
        let first = std::time::Instant::now();
        let _ = run(&ctx, &mut app);
        let first = first.elapsed().as_secs_f64() * 1000.0;
        let ms = median_ms(&ctx, &mut app);
        println!("{view:14} first frame {first:7.1} ms, then {ms:6.2} ms a frame");
    }
}

/// The Tasks board reads the "Needs you" list once a frame, not once a card:
/// with long chats and many cards waiting it stays as quick as other screens.
#[test]
fn the_tasks_screen_stays_quick_with_long_chats_and_waiting_cards() {
    let (ctx, mut app) = heavy("work");
    assert!(app.needs().len() >= 20, "cards are waiting: {}", app.needs().len());
    let ms = median_ms(&ctx, &mut app);
    assert!(ms < 8.0, "{ms:.1} ms a frame");
}

/// The screens added on 2026-12-23 stay quick with a heavy workspace.
#[test]
fn the_night_shift_second_opinions_birds_browser_doctor_discussion_and_tables_stay_quick() {
    let mut slow = Vec::new();
    for view in ["nightshift-setup", "nightshift-plan", "nightshift-run", "nightshift-report", "changes-secondop", "edit-secondop", "edit-backups", "perch", "browser-watch", "browser-human", "settings-doctor", "room-discuss", "library-tables", "threads", "delete", "projects", "project-new-pick", "project-plan", "project-plan-tools", "project-plan-fit", "project-signin", "project-no-commands", "project-dash-list-no", "project-plan-hires", "project-plan-aside", "project-hires", "project-dash", "project-dash-work", "project-finished"] {
        let (ctx, mut app) = heavy(view);
        let ms = median_ms(&ctx, &mut app);
        if ms >= 8.0 {
            slow.push(format!("{view}: {ms:.1} ms a frame"));
        }
    }
    assert!(slow.is_empty(), "{}", slow.join("\n"));
}

/// 30 agents with 2,000 messages each, 10,000 in each room, full spend books.
fn heavy(view: &str) -> (egui::Context, crate::model::App) {
        let (ctx, mut app) = app_with(view);
        let base = app.agents.iter().flat_map(|a| a.messages.iter()).find(|m| m.kind == crate::model::MsgKind::Text).cloned().unwrap();
        while app.agents.len() < 30 {
            let mut a = app.agents[0].clone();
            a.id = 9000 + app.agents.len() as u64;
            a.name = format!("Bird {}", app.agents.len());
            app.agents.push(a);
        }
        for a in app.agents.iter_mut() {
            for k in 0..2000 {
                let mut m = base.clone();
                m.id = 300_000 + k;
                m.text = format!("Answer {k}: a line long enough to wrap, with **bold** and a list:\n- one\n- two");
                a.messages.push(m);
            }
        }
        let rbase = app.channels.iter().flat_map(|c| c.messages.iter()).next().cloned().unwrap_or_else(|| base.clone());
        for ch in app.channels.iter_mut() {
            for k in 0..10_000 {
                let mut m = rbase.clone();
                m.id = 500_000 + k;
                m.text = format!("Room message {k}: a longer line so it wraps like a real answer.");
                ch.messages.push(m);
            }
        }
        let ids: Vec<u64> = app.agents.iter().map(|a| a.id).collect();
        for d in 0..200 {
            for id in &ids {
                app.spend.push(crate::spend::Row { day: 20_000 + d, agent_id: *id, agent: "x".into(), provider: "Anthropic".into(), model: "claude-sonnet".into(), t: crate::spend::Tally { runs: 3, input: 1000, cached: 9000, cache_write: 10, output: 400, cost: 0.02, unpriced: 0 }, skills: Default::default() });
            }
        }
        for j in 0..crate::spend::MAX_JOBS as u64 {
            app.job_costs.push(crate::spend::JobCost { job: j, agent_id: ids[(j % 30) as usize], room: None, msg: None, cost: 0.01, unpriced: false, tokens: 9000, model: "m".into(), day: 20_100, ..Default::default() });
        }
        (ctx, app)
}

/// Home with 30 agents of 2,000 messages each stays under 2 ms a frame:
/// faces in the list are drawn once and reused, and birds out of sight
/// aren't drawn.
#[test]
fn home_with_a_big_workspace_draws_in_under_two_milliseconds() {
    // on a thread of its own, so the scene's drawing cache is Home's alone
    let ms = std::thread::spawn(|| {
        let (ctx, mut app) = heavy("home-busy");
        median_ms(&ctx, &mut app)
    })
    .join()
    .unwrap();
    assert!(ms < 2.0, "Home took {ms:.2} ms a frame");
}

/// 20 frames a second while someone works, twice a second at rest, and
/// slower again when another app is in front.
#[test]
fn the_house_redraws_slower_at_rest_and_in_the_background() {
    assert_eq!(crate::home::pace_ms(true, true), 50);
    assert!(crate::home::pace_ms(true, false) > 50);
    assert_eq!(crate::home::pace_ms(false, true), 500);
    assert!(crate::home::pace_ms(false, false) > 500);
}

#[test]
fn a_long_diff_beside_a_long_chat_draws_in_a_few_milliseconds() {
    let (ctx, mut app) = long_chat(2000);
    let base = std::env::temp_dir().join(format!("rookery-speed-diff-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let folder = base.join("work");
    std::fs::create_dir_all(&folder).unwrap();
    crate::changes::set_root(base.join("snapshots"));
    let id = app.agents[app.selected].id;
    crate::changes::begin(id, 1, &folder, 20);
    let long: String = (0..5000).map(|k| format!("let line_{k} = {k}; // a line of an ordinary length\n")).collect();
    std::fs::write(folder.join("long.rs"), long).unwrap();
    crate::changes::finish(id).unwrap();
    app.house.in_agent = true;
    app.house.side.show(id, 1);
    let ms = median_ms(&ctx, &mut app);
    assert!(matches!(crate::workside::layout(&app, ctx.screen_rect().width()), crate::workside::Layout::Split(..)), "the diff is on screen");
    let _ = std::fs::remove_dir_all(&base);
    eprintln!("5000-line diff beside 2000 messages: median {ms:.2} ms a frame");
    assert!(ms < 8.0, "{ms:.1} ms a frame");
}
