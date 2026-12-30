// Rookery — every ready-made workflow runs start to finish with fake
// engines: agents answer as an engine would, reviews pass with quotes
// copied from the work, the doubter goes round once, approvals are given.
// Each ends on a page in Library, and nothing is sent or posted.

use crate::flow::{RunState, StepKind, StepState};
use crate::gallery::*;
use crate::model::{App, QueueState, SessionState};
use crate::providers::Provider;

fn setup() -> App {
    let mut app = App::demo();
    app.flows.clear();
    app.routines.clear();
    app.pages.clear();
    app.show_placeholders = false;
    for (k, a) in app.agents.iter_mut().enumerate() {
        a.session = SessionState::Ready;
        a.queue.clear();
        a.provider = match k {
            0 => Provider::Claude,
            1 => Provider::Codex,
            2 => Provider::Claude,
            _ => Provider::Sol,
        };
        a.permission = crate::model::Permission::Workspace;
    }
    app
}

/// What a fake engine answers to a prompt.
fn reply(prompt: &str, doubts: &mut u32) -> String {
    if prompt.starts_with("Review: check one piece of work") {
        let work = prompt.split_once("The work (version").and_then(|(_, r)| r.split_once("):\n")).map(|(_, r)| r).unwrap_or("");
        let first = work.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
        let quote: String = first.chars().take(14).collect();
        let list = prompt.split_once("The checklist:\n").map(|(_, r)| r).unwrap_or("");
        let n = list.split("\n\n").next().unwrap_or("").lines().filter(|l| !l.trim().is_empty()).count();
        return (1..=n).map(|k| format!("{k}. PASS: \"{quote}\"")).collect::<Vec<_>>().join("\n");
    }
    if prompt.contains("You are the doubter") {
        *doubts += 1;
        return if *doubts == 1 { "The claim about shipping times has no source.".into() } else { "NO OPEN DOUBTS".into() };
    }
    if let Some(rest) = prompt.strip_prefix("Reply with exactly these lines and nothing else, one per line:\n") {
        return rest.to_string();
    }
    if let Some(rest) = prompt.strip_prefix("Rewrite the text below as: ") {
        let item = rest.lines().next().unwrap_or("");
        return format!("## {item}\nThe spring mugs are here, in your words.");
    }
    if prompt.contains("one of two writers") {
        return if prompt.contains("different idea") { "Headline: Mugs for slow mornings. Idea: calm.".into() } else { "Headline: Three glazes, one mug. Idea: choice.".into() };
    }
    if prompt.starts_with("Write the launch pieces") {
        return "## Email\nSubject: Three glazes, one mug\nHi, the speckled mug is here.\n## Social posts\nThree glazes.\n\nOne mug.\n\nYour pick.\n## Product text\nA speckled stoneware mug in three glazes.".into();
    }
    if prompt.starts_with("Write a product listing") {
        return "## Title\nSpeckled stoneware mug\n## Description\nA 350 ml mug.\n## Bullet points\n- 350 ml\n- Three glazes\n- Dishwasher safe\n- Handmade\n## Search tags\nmug, stoneware".into();
    }
    if prompt.starts_with("Gather this week's facts") {
        return "12 orders (exports/orders.csv); 1 return (#orders room).".into();
    }
    if prompt.starts_with("Write this week's report") {
        return "## This week\n12 orders.\n## Numbers\n- Orders: 12\n## Worth a look\nOne return.\n## Next week\nThe spring drop.".into();
    }
    if prompt.starts_with("Research this question") {
        return "Glaze Co ships to the UK in 3 days [glazeco.example/shipping].".into();
    }
    if prompt.starts_with("Write the final answer") {
        return "## Answer\nGlaze Co.\n## What we found\nShips in 3 days [glazeco.example/shipping].\n## Still unsure\nNothing.".into();
    }
    "An answer.".into()
}

/// One round: answer every running job, give every approval, tick.
fn step(app: &mut App, doubts: &mut u32, notes: &mut Vec<String>) {
    let waiting: Vec<u64> = app.flows[0].runs.last().map(|r| r.steps.iter().filter(|s| s.state == StepState::Approval).map(|s| s.step_id).collect()).unwrap_or_default();
    for sid in waiting {
        let kind = app.flows[0].step(sid).map(|s| s.kind);
        if kind == Some(StepKind::Approval) {
            let note = if app.flows[0].step(sid).is_some_and(|s| s.name == "Choose an angle") { "Angle one, as it is" } else { "" };
            notes.push(note.to_string());
            app.answer_flow_approval_note(0, sid, true, note);
        }
    }
    let running: Vec<(usize, u64)> = app.agents.iter().enumerate().filter_map(|(i, a)| a.queue.iter().find(|q| q.state == QueueState::Running).map(|q| (i, q.id))).collect();
    for (i, qid) in running {
        let prompt = app.agents[i].prompts.get(&qid).cloned().unwrap_or_default();
        let text = reply(&prompt, doubts);
        let a = &mut app.agents[i];
        if let Some(q) = a.queue.iter_mut().find(|q| q.id == qid) {
            q.state = QueueState::Done;
        }
        a.session = SessionState::Ready;
        app.flow_job_text(qid, &text, true);
        app.flow_job_end(qid, None);
        let a = &mut app.agents[i];
        if let Some(q) = a.queue.iter_mut().find(|q| q.state == QueueState::Waiting) {
            q.state = QueueState::Running;
            a.session = SessionState::Working;
        }
    }
    app.tick_flows();
}

fn run_template(key: &str, answers: &[(&str, &str)], start: &str) -> (App, u32, Vec<String>) {
    let mut app = setup();
    let t = template(key).unwrap();
    let cast = match_cast(&app, t);
    assert!(cast.values().all(|c| c.is_some()), "{key}: every part has an agent");
    let s = Setup {
        answers: answers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
        cast: cast.into_iter().map(|(k, v)| (k, v.unwrap())).collect(),
        voice: crate::voice::Pick::Default,
    };
    let fi = app.add_from_template(key, &s).unwrap();
    assert_eq!(fi, 0);
    assert!(app.flow_problems(0).is_empty(), "{key}: ready to run: {:?}", app.flow_problems(0));
    app.start_flow(0, start).unwrap();
    let (mut doubts, mut notes) = (0, Vec::new());
    for _ in 0..40 {
        if app.flows[0].runs.last().is_some_and(|r| !r.state.open()) {
            break;
        }
        step(&mut app, &mut doubts, &mut notes);
    }
    let r = app.flows[0].runs.last().unwrap();
    let states: Vec<String> = r.steps.iter().map(|s| format!("{}:{:?}:{}", s.step_id, s.state, s.error)).collect();
    assert!(r.state == RunState::Done, "{key} ended {:?}: {states:?} {}", r.state, r.result);
    (app, doubts, notes)
}

fn page_text(app: &App, title: &str) -> String {
    let p = app.pages.iter().find(|p| p.title == title).unwrap_or_else(|| panic!("no page {title}: {:?}", app.pages.iter().map(|p| p.title.clone()).collect::<Vec<_>>()));
    p.blocks.iter().map(|b| format!("{:?}", b.kind)).collect::<Vec<_>>().join("\n")
}

fn nothing_went_out(before: &App, after: &App) {
    let msgs = |a: &App| a.channels.iter().map(|c| c.messages.len()).sum::<usize>();
    assert_eq!(msgs(before), msgs(after), "nothing was posted in a room");
}

#[test]
fn the_launch_campaign_runs_start_to_finish_and_lands_on_a_page() {
    let before = setup();
    let (app, _, notes) = run_template("launch", &[("thing", "the speckled mug"), ("who", "people who follow the shop"), ("page", "Mug launch")], "Out on Friday, from \u{00a3}18");
    let r = app.flows[0].runs.last().unwrap();
    // the two angles were written apart: neither prompt holds the other's answer
    let jobs: Vec<String> = app.agents.iter().flat_map(|a| a.prompts.values().cloned()).collect();
    assert!(jobs.iter().filter(|p| p.contains("one of two writers")).all(|p| !p.contains("Headline:")));
    // the choice went on to the writer
    assert!(jobs.iter().any(|p| p.starts_with("Write the launch pieces") && p.contains("The person's choice: Angle one, as it is")), "{notes:?}");
    assert!(r.steps.iter().any(|s| s.review.is_some()), "the review ran");
    let page = page_text(&app, "Mug launch");
    for part in ["Email", "Social posts", "Product text", "Subject: Three glazes"] {
        assert!(page.contains(part), "{part} on the page: {page}");
    }
    nothing_went_out(&before, &app);
}

#[test]
fn the_weekly_report_runs_and_brings_one_page_up_to_date_with_a_switched_off_schedule() {
    let (mut app, _, _) = run_template("weekly", &[("about", "the shop"), ("page", "Shop week")], "");
    assert!(page_text(&app, "Shop week").contains("Worth a look"));
    let r = app.routines.iter().find(|r| r.flow_id == Some(app.flows[0].id)).expect("a schedule");
    assert!(!r.enabled, "it waits to be turned on");
    // a second week: the same page, its first version kept
    app.start_flow(0, "").unwrap();
    let (mut d, mut n) = (0, Vec::new());
    for _ in 0..10 {
        step(&mut app, &mut d, &mut n);
    }
    assert_eq!(app.pages.iter().filter(|p| p.title == "Shop week").count(), 1);
    assert!(app.pages.iter().find(|p| p.title == "Shop week").unwrap().versions.len() >= 2);
}

#[test]
fn research_goes_round_with_its_doubter_until_no_doubt_is_open() {
    let (app, doubts, _) = run_template("research", &[("question", "Which glaze suppliers ship fast?"), ("page", "Glaze suppliers")], "");
    assert_eq!(doubts, 2, "one doubt, then none");
    let page = page_text(&app, "Glaze suppliers");
    assert!(page.contains("glazeco.example"));
    // the researcher and the doubter are different agents
    let f = &app.flows[0];
    let who = |n: &str| f.steps.iter().find(|s| s.name == n).and_then(|s| s.agent_id);
    assert_ne!(who("Research"), who("Doubt it"));
}

#[test]
fn the_product_listing_runs_and_lands_on_a_page() {
    let before = setup();
    let (app, _, _) = run_template("listing", &[("thing", "speckled mug"), ("page", "Mug listing")], "");
    let page = page_text(&app, "Mug listing");
    for part in ["Title", "Bullet points", "Search tags"] {
        assert!(page.contains(part));
    }
    nothing_went_out(&before, &app);
}

#[test]
fn one_text_becomes_one_piece_per_format() {
    let (app, _, _) = run_template("many", &[("formats", "A newsletter blurb\nThree social posts\nA video script"), ("page", "Spring everywhere")], "The spring mugs are here: three new glazes.");
    let page = page_text(&app, "Spring everywhere");
    for f in ["A newsletter blurb", "Three social posts", "A video script"] {
        assert!(page.contains(f), "{f}: {page}");
    }
}

#[test]
fn parts_that_work_apart_need_two_agents_and_every_part_needs_one() {
    let mut app = setup();
    let a = app.agents[0].id;
    let s = Setup { cast: [("writer".to_string(), a), ("writer2".to_string(), a), ("reviewer".to_string(), a)].into_iter().collect(), ..Default::default() };
    assert!(app.add_from_template("launch", &s).unwrap_err().contains("two different agents"));
    let s = Setup { cast: [("writer".to_string(), a)].into_iter().collect(), ..Default::default() };
    assert!(app.add_from_template("launch", &s).unwrap_err().contains("Pick an agent"));
    // a missing part can be made: it asks before any change
    let t = template("launch").unwrap();
    let before = app.agents.len();
    let id = app.make_for_role(t, "reviewer").unwrap();
    assert_eq!(app.agents.len(), before + 1);
    let made = app.agent_by_id(id).unwrap();
    assert!(made.name.starts_with("Reviewer"));
    assert!(made.permission == crate::model::Permission::Ask);
}

#[test]
fn every_card_says_what_it_needs_gives_and_costs_and_none_sends() {
    for t in ALL.iter() {
        assert!(!t.gets.is_empty() && !t.needs.is_empty() && !t.agent_steps.is_empty());
        assert!((3..=4).contains(&t.asks.len()) || t.asks.len() == 3, "3 or 4 questions");
        let f = build(t, &Setup::default(), 1);
        assert!(f.steps.iter().filter(|s| s.kind == StepKind::Output).all(|s| s.output == crate::flow::OutputTo::Page), "{}: ends on a page", t.key);
        assert!(agent_step_count(t) >= 1);
    }
}

#[test]
fn the_launch_review_checks_the_brand_voice_too() {
    let mut app = setup();
    let id = app.voice_save(None, "Plain", crate::voice::Text { tone: "Warm, plain".into(), avoid_words: "synergy".into(), ..Default::default() }).unwrap();
    let t = template("launch").unwrap();
    let cast = match_cast(&app, t).into_iter().map(|(k, v)| (k, v.unwrap())).collect();
    app.add_from_template("launch", &Setup { cast, voice: crate::voice::Pick::Use(id), ..Default::default() }).unwrap();
    let f = &app.flows[0];
    let review = f.steps.iter().find(|s| s.kind == StepKind::Review).unwrap();
    let task = f.steps.iter().find(|s| s.name == "Write it all").unwrap().text.clone();
    let list = app.review_list(0, &review.checklist, &task);
    assert!(list.last().unwrap().contains("brand voice \"Plain\""), "{list:?}");
}
