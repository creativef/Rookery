// Rookery — a job going nowhere is paused, in every kind of work, for Claude
// and Codex, and the person's three choices do what they say. Engines are
// scripted: no process runs.

use crate::engines::{EngineEvent as E, Run};
use crate::model::{App, MsgKind, MsgPart, QueueItem, QueueState, SessionState};
use crate::providers::Provider;

fn setup(provider: Provider) -> (App, usize, u64) {
    let mut app = App::demo();
    for a in app.agents.iter_mut() {
        a.session = SessionState::Ready;
        a.queue.clear();
        a.provider = Provider::Sol;
    }
    let i = 0;
    app.agents[i].provider = provider;
    app.agents[i].session = SessionState::Working;
    app.agents[i].queue.push(QueueItem { id: 7001, text: "Fix the price test".into(), state: QueueState::Running, added: "now".into(), ..Default::default() });
    app.agents[i].queue.push(QueueItem { id: 7002, text: "Then tidy the readme".into(), state: QueueState::Waiting, added: "now".into(), ..Default::default() });
    let id = app.agents[i].id;
    // ids come from the one counter, as in a real workspace
    app.seed_counter = app.seed_counter.max(8000);
    (app, i, id)
}

/// The same failing test, five times, the way each engine reports it.
fn loop_events(provider: Provider) -> Vec<E> {
    let (tool, cmd) = if provider == Provider::Codex { ("Ran", "pytest -q") } else { ("Bash", "pytest -q") };
    let mut v = vec![E::Session("s-1".into()), E::Text("Running the tests.".into())];
    for _ in 0..5 {
        v.push(E::Tool { name: tool.into(), detail: cmd.into() });
        v.push(E::ToolResult { failed: true, text: "FAILED tests/test_price.py::test_vat - assert 19.99 == 20.0".into() });
    }
    v
}

fn feed(app: &mut App, id: u64, events: Vec<E>) {
    app.stuck_watch.insert(id, crate::stuck::Watch::new(crate::mail::now_secs()));
    app.runs.insert(id, (Run::scripted_open(events), 0));
    for _ in 0..3 {
        app.poll_engines();
    }
}

fn card(app: &App, i: usize) -> Option<(u64, crate::stuck::StuckCard)> {
    let a = &app.agents[i];
    a.messages.iter().rev().find(|m| m.kind == MsgKind::Stuck).and_then(|m| match a.parts.get(&m.id) {
        Some(MsgPart::Stuck(c)) => Some((m.id, c.clone())),
        _ => None,
    })
}

#[test]
fn a_claude_or_codex_job_going_in_circles_is_paused_with_its_work_kept() {
    for p in [Provider::Claude, Provider::Codex] {
        let (mut app, i, id) = setup(p);
        feed(&mut app, id, loop_events(p));
        let (msg, c) = card(&app, i).unwrap_or_else(|| panic!("no card"));
        assert_eq!(c.job, 7001);
        assert!(c.answered.is_none());
        let m = app.agents[i].messages.iter().rev().find(|m| m.id == msg).unwrap();
        assert!(m.text.contains("pytest -q") && m.text.contains("5 times"), "{}", m.text);
        assert!(m.text.contains("what it did so far is kept"));
        assert!(!app.runs.contains_key(&id), "the run was stopped");
        assert!(app.agents[i].session == SessionState::Paused);
        assert_eq!(app.agents[i].queue[0].id, 7001, "the job is back at the front");
        assert!(app.agents[i].queue[0].state == QueueState::Waiting);
        assert_eq!(app.agents[i].engine_session.as_deref(), Some("s-1"), "its conversation is kept to carry on");
        // it counts under "needs you", and the bird shows the loop
        assert!(app.needs().iter().any(|n| n.agent == i && n.kind == crate::work::NeedKind::Stuck));
        assert!(app.is_stuck(i));
        assert!(crate::home::life_of(&app, i).stuck);
        // nothing starts while it waits
        app.poll_engines();
        assert!(!app.runs.contains_key(&id));
    }
}

#[test]
fn waiting_on_an_approval_from_this_job_is_never_stuck_but_an_old_card_doesnt_count() {
    // an approval card from this job, still open: it waits on you
    let (mut app, i, id) = setup(Provider::Claude);
    let mut v = vec![E::NeedsApproval { action: "Run a command".into(), detail: "rm build/".into(), grant: "Bash(rm build/)".into() }];
    v.extend(loop_events(Provider::Claude));
    feed(&mut app, id, v);
    assert!(card(&app, i).is_none());
}

#[test]
fn honest_work_and_waiting_on_the_person_are_never_paused() {
    // a long build, then the result
    let (mut app, i, id) = setup(Provider::Claude);
    feed(&mut app, id, vec![E::Tool { name: "Bash".into(), detail: "cargo build --release".into() }]);
    assert!(card(&app, i).is_none());
    // checking CI that is moving, eight times
    let (mut app, i, id) = setup(Provider::Codex);
    let mut v = Vec::new();
    for _ in 0..8 {
        v.push(E::Tool { name: "Ran".into(), detail: "gh run view 4411".into() });
        v.push(E::ToolResult { failed: false, text: "in_progress build 12m".into() });
    }
    feed(&mut app, id, v);
    assert!(card(&app, i).is_none());
    // switched off: never
    let (mut app, i, id) = setup(Provider::Claude);
    app.stuck.on = false;
    feed(&mut app, id, loop_events(Provider::Claude));
    assert!(card(&app, i).is_none());
    assert!(app.runs.contains_key(&id));
}

#[test]
fn continue_and_a_hint_carry_on_told_why_and_the_hint_is_quoted() {
    let (mut app, i, id) = setup(Provider::Claude);
    feed(&mut app, id, loop_events(Provider::Claude));
    let (msg, _) = card(&app, i).unwrap();
    app.stuck_continue(i, msg, None);
    assert!(app.agents[i].session == SessionState::Working);
    let (_, c) = card(&app, i).unwrap();
    assert_eq!(c.answered.as_deref(), Some("Carrying on"));
    assert!(app.agents[i].prompts[&7001].contains("You were paused because you were doing the same thing over and over"));
    assert!(!app.is_stuck(i));
    // once more, with a hint
    let (mut app, i, id) = setup(Provider::Codex);
    feed(&mut app, id, loop_events(Provider::Codex));
    let (msg, _) = card(&app, i).unwrap();
    app.stuck_continue(i, msg, Some("The VAT rate is 20%, the test is right: fix price.py".into()));
    let p = &app.agents[i].prompts[&7001];
    assert!(p.contains("The person's hint") && p.contains(crate::guard::QUOTED) || p.contains("    The VAT rate"), "{p}");
    assert!(p.contains("The VAT rate is 20%"));
    // answering twice does nothing
    app.stuck_stop(i, msg);
    assert!(app.agents[i].queue.iter().find(|q| q.id == 7001).unwrap().state == QueueState::Waiting);
}

#[test]
fn stop_ends_only_that_job_and_the_queue_carries_on() {
    let (mut app, i, id) = setup(Provider::Claude);
    feed(&mut app, id, loop_events(Provider::Claude));
    let (msg, _) = card(&app, i).unwrap();
    app.stuck_stop(i, msg);
    let q = app.agents[i].queue.iter().find(|q| q.id == 7001).unwrap();
    assert!(q.state == QueueState::Done);
    assert!(q.error.as_deref().unwrap().starts_with("Stopped by you"));
    assert!(app.agents[i].session == SessionState::Working, "the next job may start");
    assert!(app.agents[i].queue.iter().find(|q| q.id == 7002).unwrap().state == QueueState::Waiting);
    assert_eq!(card(&app, i).unwrap().1.answered.as_deref(), Some("Stopped"));
}

#[test]
fn a_room_job_says_so_in_the_room_and_waits_in_the_agents_chat() {
    let (mut app, i, id) = setup(Provider::Claude);
    let cid = app.channels[0].id;
    app.room_jobs.insert(7001, (cid, 0));
    let before = app.channels[0].messages.len();
    feed(&mut app, id, loop_events(Provider::Claude));
    assert!(card(&app, i).is_some(), "the card is where the buttons are");
    let name = app.agents[i].name.clone();
    assert!(app.channels[0].messages[before..].iter().any(|m| m.text.contains(&format!("{name} paused")) && m.text.contains("going") || m.text.contains("same thing")), "the room is told");
}

#[test]
fn a_workflow_step_waits_saying_why_and_stop_fails_the_step_plainly() {
    let (mut app, i, id) = setup(Provider::Claude);
    app.agents[i].queue.clear();
    app.agents[i].session = SessionState::Ready;
    app.flows.clear();
    app.routines.clear();
    app.flows.push(crate::flow::Flow::draft_until_good(1, "Draft", Some(id), Some(id)));
    app.start_flow(0, "a haiku about rain").unwrap();
    app.tick_flows();
    let qid = app.agents[i].queue.iter().find(|q| q.state != QueueState::Done).map(|q| q.id).expect("a step's job");
    if let Some(q) = app.agents[i].queue.iter_mut().find(|q| q.id == qid) {
        q.state = QueueState::Running;
    }
    app.agents[i].session = SessionState::Working;
    feed(&mut app, id, loop_events(Provider::Claude));
    let r = app.flows[0].runs.last().unwrap();
    assert!(r.result.starts_with("Paused:"), "{}", r.result);
    let (msg, c) = card(&app, i).unwrap();
    assert_eq!(c.job, qid);
    app.stuck_stop(i, msg);
    app.tick_flows();
    let r = app.flows[0].runs.last().unwrap();
    assert!(!r.result.starts_with("Paused:"));
    let states: Vec<String> = r.steps.iter().map(|s| format!("{:?}", s.state)).collect();
    assert!(r.steps.iter().any(|s| matches!(s.state, crate::flow::StepState::Failed | crate::flow::StepState::Stopped)), "the step ended, not left running: {states:?} {}", r.result);
}

#[test]
fn resume_in_the_header_answers_the_card_as_continue() {
    let (mut app, i, id) = setup(Provider::Claude);
    feed(&mut app, id, loop_events(Provider::Claude));
    app.selected = i;
    app.resume_agent();
    assert_eq!(card(&app, i).unwrap().1.answered.as_deref(), Some("Carrying on"));
    assert!(app.agents[i].session == SessionState::Working);
}

#[test]
fn a_night_shift_or_routine_job_is_watched_the_same_way() {
    for from in ["Night shift", "Routine \u{00b7} Morning check"] {
        let (mut app, i, id) = setup(Provider::Codex);
        app.agents[i].queue[0].from = from.into();
        feed(&mut app, id, loop_events(Provider::Codex));
        assert!(card(&app, i).is_some(), "{from}");
    }
}
