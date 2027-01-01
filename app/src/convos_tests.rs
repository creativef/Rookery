use super::*;
use crate::model::engine_run::engine_tests::{claude_agent_for, fake_claude_for};
use crate::model::{Approval, ApprovalState};
use std::time::{Duration, Instant};

fn run(app: &mut App, i: usize, text: &str) {
    app.selected = i;
    app.agents[i].draft = text.into();
    app.pending.clear();
    app.send_composer();
    settle(app);
}

fn settle(app: &mut App) {
    let start = Instant::now();
    loop {
        app.tick_time(0.016);
        app.poll_engines();
        if app.runs.is_empty() && app.agents.iter().all(|a| !a.provider.is_real() || a.session != SessionState::Working) {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(15), "the run did not finish");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn said(a: &Agent) -> Vec<&str> {
    a.messages.iter().filter(|m| m.speaker == Speaker::Me).map(|m| m.text.as_str()).collect()
}

fn agent(tag: &str, provider: Provider) -> (App, usize, std::path::PathBuf) {
    let dir = fake_claude_for(tag);
    for f in ["args.txt", "prompt.txt", "codex-args.txt", "codex-prompt.txt"] {
        let _ = std::fs::remove_file(dir.join(f));
    }
    let mut app = App::demo();
    let i = claude_agent_for(&mut app, &dir);
    app.agents[i].provider = provider;
    app.review_every = 0;
    (app, i, dir)
}

fn read(dir: &std::path::Path, f: &str) -> String {
    std::fs::read_to_string(dir.join(f)).unwrap()
}

#[test]
fn a_new_conversation_starts_clean_at_the_engine_and_the_earlier_one_carries_on() {
    for (p, tag, args, prompt, session) in [
        (Provider::Claude, "convo-claude", "args.txt", "prompt.txt", "sess-123"),
        (Provider::Codex, "convo-codex", "codex-args.txt", "codex-prompt.txt", "0199a213-81c0-7800-8aa1-bbab2a035a53"),
    ] {
        let (mut app, i, dir) = agent(tag, p);
        run(&mut app, i, "The ladder idea");
        // the sample run ends with a request: answer it
        let cards: Vec<u64> = app.agents[i].messages.iter().filter(|m| app.need_of_msg(i, m)).map(|m| m.id).collect();
        for c in cards {
            assert!(!app.new_convo(i), "a request waits: {tag}");
            app.answer_approval(i, c, false);
        }
        assert_eq!(app.agents[i].engine_session.as_deref(), Some(session));
        assert!(app.new_convo(i));
        let a = &app.agents[i];
        assert!(a.messages.is_empty() && a.parts.is_empty() && a.engine_session.is_none() && a.brief_sent.is_empty() && a.context_used == 0);
        assert_eq!(a.convos.len(), 1);
        assert_eq!(a.convos[0].title, "The ladder idea");

        run(&mut app, i, "A puzzle night");
        assert!(!read(&dir, args).contains("resume"), "{tag}: nothing of the earlier one reaches the engine");
        let sent = read(&dir, prompt);
        assert!(sent.contains("A puzzle night") && !sent.contains("ladder"), "{sent}");
        if p == Provider::Codex {
            assert!(sent.contains("---"), "a new Codex conversation gets the brief again");
        }

        // back to the first one: the engine's own conversation is resumed
        let cards: Vec<u64> = app.agents[i].messages.iter().filter(|m| app.need_of_msg(i, m)).map(|m| m.id).collect();
        for c in cards {
            app.answer_approval(i, c, false);
        }
        let first = app.agents[i].convos[0].id;
        app.agents[i].convos[0].engine_session = Some("first-session".into());
        assert!(app.open_convo(i, first));
        assert_eq!(said(&app.agents[i]), ["The ladder idea"]);
        assert_eq!(app.agents[i].convos.len(), 1);
        assert_eq!(app.agents[i].convos[0].title, "A puzzle night");
        run(&mut app, i, "And the prizes?");
        assert!(read(&dir, args).contains("resume\nfirst-session"), "{}", read(&dir, args));
        assert!(!read(&dir, prompt).contains("Rookery's own record"));
    }
}

#[test]
fn a_conversation_the_engine_dropped_is_started_again_from_the_text_kept_here() {
    for (p, tag, args, prompt) in [(Provider::Claude, "convo-gone", "args.txt", "prompt.txt"), (Provider::Codex, "convo-gone-codex", "codex-args.txt", "codex-prompt.txt")] {
        let (mut app, i, dir) = agent(tag, p);
        run(&mut app, i, "Rounds are on Tuesdays");
        app.agents[i].engine_session = Some("gone-session".into());
        run(&mut app, i, "Which day again?");
        let sent = read(&dir, prompt);
        assert!(!read(&dir, args).contains("resume"));
        assert!(sent.contains("Person: Rounds are on Tuesdays") && sent.trim_end().ends_with("Which day again?"), "{sent}");
        assert_eq!(sent.matches("Which day again?").count(), 1, "{sent}");
        let a = &app.agents[i];
        assert!(!a.retell && a.engine_session.as_deref() != Some("gone-session"));
        assert_eq!(a.messages.iter().filter(|m| m.text.contains("no longer has its copy")).count(), 1);
        assert!(!a.messages.iter().any(|m| m.text.contains("stopped with an error")), "the person sees no failure");
    }
}

#[test]
fn it_waits_while_something_is_still_on_its_way_here() {
    let (mut app, i, _) = agent("convo-busy", Provider::Claude);
    app.selected = i;
    app.agents[i].draft = "Long job".into();
    app.pending.clear();
    app.send_composer();
    assert!(!app.new_convo(i));
    assert!(app.toast.as_ref().unwrap().0.contains("still working"));
    assert_eq!(app.agents[i].convos.len(), 0);

    // after Stop it can, and the unanswered message stays with its conversation
    app.stop_agent();
    app.agents[i].grants.push("Bash(npm test)".into());
    assert!(app.new_convo(i));
    let a = &app.agents[i];
    assert!(a.queue.is_empty() && a.prompts.is_empty() && a.grants.is_empty(), "nothing allowed there counts here");
    assert!(a.session == SessionState::Ready);
    assert_eq!(a.convos[0].queue.len(), 1);
    let id = a.convos[0].id;
    assert!(app.open_convo(i, id));
    let a = &app.agents[i];
    assert!(a.queue.len() == 1 && a.prompts.len() == 1 && a.grants.len() == 1 && a.session == SessionState::Stopped);
    assert!(a.convos.is_empty(), "the empty one in between is not kept");

    // an open request
    app.agents[i].queue.clear();
    app.agents[i].session = SessionState::Ready;
    let card = app.push_engine_message(i, Speaker::Agent, MsgKind::Approval, "x".into());
    app.agents[i].parts.insert(card, MsgPart::Approval(Approval { action: "Run".into(), detail: "ls".into(), state: ApprovalState::Pending, grant: "Bash(ls)".into() }));
    assert!(app.convo_busy(i).unwrap().contains("waiting for your answer"));
    app.answer_approval(i, card, false);
    assert!(app.convo_busy(i).is_none());

    // a job from a routine isn't the person's: it stays with the agent
    app.agents[i].session = SessionState::Paused;
    app.agents[i].queue.push(QueueItem { id: 1, text: "Morning check".into(), from: "Routine \u{b7} Morning check".into(), ..Default::default() });
    assert!(app.new_convo(i));
    assert!(app.agents[i].queue.len() == 1 && app.agents[i].session == SessionState::Paused);
}

#[test]
fn a_room_job_under_way_does_not_hold_it_back_and_keeps_its_own_session() {
    let (mut app, i, _) = agent("convo-room", Provider::Claude);
    run(&mut app, i, "Hello");
    let cards: Vec<u64> = app.agents[i].messages.iter().filter(|m| app.need_of_msg(i, m)).map(|m| m.id).collect();
    for c in cards {
        app.answer_approval(i, c, false);
    }
    let room = app.channels[0].id;
    let id = app.agents[i].id;
    app.agents[i].room_sessions.insert(room, "room-session".into());
    app.agents[i].queue.push(QueueItem { id: 77, text: "room".into(), state: QueueState::Running, ..Default::default() });
    app.agents[i].session = SessionState::Working;
    app.room_jobs.insert(77, (room, id));
    assert!(app.new_convo(i));
    let a = &app.agents[i];
    assert!(a.session == SessionState::Working && a.queue.iter().any(|q| q.id == 77));
    assert_eq!(a.room_sessions.get(&room).map(String::as_str), Some("room-session"));
}

#[test]
fn another_engine_gets_the_text_and_says_so_once() {
    let (mut app, i, dir) = agent("convo-moved", Provider::Codex);
    run(&mut app, i, "Rounds are on Tuesdays");
    app.new_convo(i);
    app.agents[i].provider = Provider::Claude;
    let id = app.agents[i].convos[0].id;
    for _ in 0..2 {
        assert!(app.open_convo(i, id));
        app.put_away(i);
    }
    assert!(app.open_convo(i, id));
    assert_eq!(app.agents[i].messages.iter().filter(|m| m.text.contains("hasn't seen this conversation")).count(), 1);
    run(&mut app, i, "Which day again?");
    assert!(read(&dir, "prompt.txt").contains("Person: Rounds are on Tuesdays"));
    assert!(!read(&dir, "args.txt").contains("--resume"));
}

#[test]
fn search_finds_earlier_conversations_and_opens_them() {
    let (mut app, i, _) = agent("convo-find", Provider::Claude);
    app.agents[i].session = SessionState::Ready;
    let mid = app.push_engine_message(i, Speaker::Me, MsgKind::Text, "the heliotrope plan".into());
    app.new_convo(i);
    assert!(crate::palette::found(&app, "heliotrope").len() == 1);
    app.show_chat_message(i, mid);
    assert_eq!(app.board_ui.jump_to, Some(mid));
    assert_eq!(said(&app.agents[i]), ["the heliotrope plan"]);
}

#[test]
fn conversations_survive_a_restart_count_in_backups_and_are_not_copied() {
    let (mut app, i, dir) = agent("convo-save", Provider::Claude);
    app.push_engine_message(i, Speaker::Me, MsgKind::Text, "one".into());
    app.agents[i].engine_session = Some("s-1".into());
    app.new_convo(i);
    app.push_engine_message(i, Speaker::Me, MsgKind::Text, "two".into());
    let v = serde_json::to_value(crate::persist::Persist::from_app(&app)).unwrap();
    let shown: usize = app.agents.iter().map(|a| a.messages.len()).sum::<usize>() + app.channels.iter().map(|c| c.messages.len()).sum::<usize>();
    assert_eq!(crate::backup::message_count(&v), shown + 1);
    let path = dir.join("state.json");
    std::fs::write(&path, v.to_string()).unwrap();
    let mut b = App::demo();
    crate::persist::load_from(&mut b, &path);
    // stand-ins aren't loaded unless switched on, so the place may differ
    let i = b.agents.iter().position(|a| a.id == 4242).unwrap();
    let a = &b.agents[i];
    assert_eq!(a.convos[0].engine_session.as_deref(), Some("s-1"));
    assert_eq!(said(a), ["two"]);
    b.duplicate_agent(i);
    assert!(b.agents[i + 1].convos.is_empty());
    let id = b.agents[i].convos[0].id;
    b.delete_convo(i, id);
    assert!(b.agents[i].convos.is_empty());
    assert_eq!(said(&b.agents[i]), ["two"]);
}

#[test]
fn a_memory_review_still_reads_what_was_said_before_a_new_conversation() {
    let (mut app, i, _) = agent("convo-review", Provider::Claude);
    app.push_engine_message(i, Speaker::Me, MsgKind::Text, "I prefer Tuesdays".into());
    app.new_convo(i);
    let last = app.push_engine_message(i, Speaker::Me, MsgKind::Text, "A new idea".into());
    let (prompt, _, upto) = app.review_prompt(app.agents[i].id).unwrap();
    assert!(prompt.find("I prefer Tuesdays").unwrap() < prompt.find("A new idea").unwrap());
    assert_eq!(upto, last);
}

#[test]
fn the_list_opens_picks_and_closes_with_the_mouse() {
    let ctx = egui::Context::default();
    install_fonts(&ctx);
    let mut app = App::demo();
    app.onboarded = true;
    demo(&mut app, "convo-new");
    SHOW_LIST.with(|s| s.set(true));
    let i = app.selected;
    let pop = popup_id(app.agents[i].id);
    let frame = |app: &mut App, events: Vec<egui::Event>| {
        let mut input = egui::RawInput { events, ..Default::default() };
        input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1190.0, 780.0)));
        let _ = ctx.run(input, |ctx| crate::shell::shell(ctx, app));
    };
    let click = |app: &mut App, at: egui::Pos2| {
        for pressed in [true, false] {
            frame(app, vec![egui::Event::PointerMoved(at), egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }]);
        }
        frame(app, vec![]);
    };
    for _ in 0..3 {
        frame(&mut app, vec![]);
    }
    let r = ctx.memory(|m| m.area_rect(pop.with("list"))).expect("the list is up");
    click(&mut app, egui::pos2(r.left() + 60.0, r.bottom() - 30.0));
    assert!(said(&app.agents[i])[0].starts_with("Plan the autumn"), "the lowest is the oldest");
    assert!(!ctx.memory(|m| m.is_popup_open(pop)));
    // again from its button, then away with a click beside it
    let button = egui::pos2(r.left() + 20.0, r.top() - 14.0);
    click(&mut app, button);
    assert!(ctx.memory(|m| m.is_popup_open(pop)), "the button opens it");
    click(&mut app, button);
    assert!(!ctx.memory(|m| m.is_popup_open(pop)), "and closes it");
    click(&mut app, button);
    click(&mut app, egui::pos2(r.left() + 60.0, 600.0));
    assert!(!ctx.memory(|m| m.is_popup_open(pop)), "a click elsewhere closes it");
}

/// Real Claude Code and Codex, signed in on this Mac (a few small runs).
/// ROOKERY_CONVO_E2E=claude or codex.
#[test]
#[ignore]
fn real_engines_start_clean_and_remember_when_reopened() {
    let Ok(which) = std::env::var("ROOKERY_CONVO_E2E") else { return };
    let dir = std::env::temp_dir().join(format!("rookery-convo-e2e-{which}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = App::demo();
    app.review_every = 0;
    app.agents.truncate(1);
    let i = 0;
    app.agents[i].provider = if which == "codex" { Provider::Codex } else { Provider::Claude };
    app.agents[i].workspace = dir.display().to_string();
    app.agents[i].model.clear();
    app.agents[i].queue.clear();
    app.agents[i].messages.clear();
    app.agents[i].parts.clear();
    app.agents[i].session = SessionState::Ready;
    app.selected = i;
    let ask = |app: &mut App, text: &str| -> String {
        app.pending.clear();
        app.agents[i].draft = text.into();
        app.send_composer();
        let start = Instant::now();
        loop {
            app.poll_engines();
            if app.runs.is_empty() && app.agents[i].session != SessionState::Working {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(150));
            std::thread::sleep(Duration::from_millis(50));
        }
        let said = app.agents[i].messages.last().map(|m| m.text.clone()).unwrap_or_default();
        println!("{which}: {text}\n  -> {said}");
        said
    };
    ask(&mut app, "For this chat only: the codeword is marmalade-42. Don't save it anywhere. Just answer ok.");
    assert!(app.new_convo(i), "{:?}", app.convo_busy(i));
    let fresh = ask(&mut app, "What codeword did I give you earlier? If you don't know one, answer only: unknown");
    assert!(!fresh.contains("marmalade"), "{fresh}");
    let first = app.agents[i].convos[0].id;
    assert!(app.open_convo(i, first));
    let back = ask(&mut app, "What is the codeword? Answer with it only.");
    assert!(back.contains("marmalade-42"), "{back}");
    // and when the engine has lost it
    app.agents[i].engine_session = Some("11111111-2222-4333-8444-555555555555".into());
    let again = ask(&mut app, "Once more, what is the codeword? Answer with it only.");
    assert!(again.contains("marmalade-42"), "{again}");
}
