//! Whether the team suits the plan, requests that need a result, and
//! sign-ins on the project's page.

use serde_json::json;

use crate::browsing::Choice;
use crate::model::*;
use crate::project_fit::*;
use crate::project_run::{Reply, COULDNT};
use crate::project_try::{Found, Need};
use crate::projects::*;
use crate::projects_tests::*;

fn started(tag: &str) -> (Team, u64) {
    let mut t = team(tag);
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.plan(id);
    t.app.approve_project(id).unwrap();
    t.app.tick_projects();
    (t, id)
}
impl Team {
    fn chief_heard(&self, id: u64) -> String {
        let j = self.p(id).chief_job.clone().expect("the chief has a job");
        self.app.agent_by_id(j.agent).unwrap().prompts[&j.qid].clone()
    }
    fn set(&mut self, id: u64, f: impl Fn(&mut Agent)) {
        self.app.agents.iter_mut().filter(|a| a.id == id).for_each(f);
    }
}

// ------------------------------------------------------------ the team

#[test]
fn a_models_own_name_says_light_or_strong_and_anything_else_is_unknown() {
    for m in ["claude-haiku-5-5", "openai/gpt-5-mini", "gemini-3-flash", "llama3:8b"] {
        assert!(grade(m) == Grade::Light, "{m}");
    }
    for m in ["claude-opus-5-5", "sonnet", "gpt-6.3-astra"] {
        assert!(grade(m) == Grade::Strong, "{m}");
    }
    for m in ["", "Claude Code default", "gemini-3-pro", "minimax-m3", "qwen3:70b", "solar-1"] {
        assert!(grade(m) == Grade::Unknown, "{m}: never guessed");
    }
}

#[test]
fn a_light_model_on_the_riskiest_line_is_said_with_a_way_out_and_stops_nothing() {
    let mut t = team("fit-light");
    let (b, chief) = (t.build, t.chief);
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.set(b, |a| a.model = "claude-haiku-5-5".into());
    t.chief_says(id, "{}");
    let said = t.chief_heard(id);
    assert!(said.contains("a light model") && said.contains("Give stage 1 to a strong model"), "the chief knows before it plans");
    let (hb, ht) = (t.h(t.build), t.h(t.test));
    t.chief_says(id, &format!("{{\"items\": [{{\"text\": \"It opens\", \"builder\": \"{hb}\", \"tester\": \"{ht}\"}}], \"team\": [{{\"agent\": \"{hb}\", \"builds\": true}}, {{\"agent\": \"{ht}\", \"tests\": true}}]}}"));
    let f = t.app.fits(t.p(id));
    assert!(f.len() == 1 && f[0].agent == b && f[0].text.contains("light model"), "{f:?}");
    assert!(matches!(&f[0].fix, Fix::Model { label, .. } if label.contains("Opus")));
    assert_eq!(t.app.agent_by_id(b).unwrap().model, "claude-haiku-5-5", "nothing changes by itself");
    // kept: it's quiet until the facts change
    t.app.keep_fit(id, &f[0].key);
    assert!(t.app.fits(t.p(id)).is_empty());
    t.set(b, |a| a.model = "claude-haiku-4-5".into());
    let f = t.app.fits(t.p(id));
    assert_eq!(f.len(), 1, "another model is another matter");
    t.app.mend_fit(id, &f[0]);
    assert!(t.app.fits(t.p(id)).is_empty() && t.app.agent_by_id(b).unwrap().model.contains("opus"));
    // unknown isn't weak
    t.set(b, |a| a.model = "house-model".into());
    assert!(t.app.fits(t.p(id)).is_empty() && t.app.runs_on(b).contains("strength unknown"));
    // and a remark never stops the yes
    t.set(b, |a| a.model = "claude-haiku-5-5".into());
    t.app.projects.get_mut(id).unwrap().wrote = t.app.engine_of(b);
    t.set(chief, |a| a.model = "claude-haiku-5-5".into());
    t.app.projects.get_mut(id).unwrap().trials.clear();
    let te = t.test;
    t.set(te, |a| a.model = "claude-haiku-5-5".into());
    t.app.tick_projects();
    t.app.approve_project(id).unwrap();
}

#[test]
fn a_tester_who_isnt_one_can_be_swapped_or_a_new_one_drafted() {
    let mut t = team("fit-tester");
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.plan(id);
    assert!(t.app.fits(t.p(id)).is_empty(), "{:?}", t.app.fits(t.p(id)));
    let te = t.test;
    let other = t.app.agents[3].id;
    t.set(te, |a| a.role = "Researcher".into());
    t.set(other, |a| {
        a.role = "Writes texts".into();
        a.provider = crate::providers::Provider::Claude;
    });
    let f = t.app.fits(t.p(id));
    assert!(f.len() == 1 && f[0].fix == Fix::Draft && f[0].text.contains("Researcher"), "{f:?}");
    let n = t.app.agents.len();
    t.app.mend_fit(id, &f[0]);
    assert!(t.app.agents.len() == n && t.p(id).hires.len() == 1 && t.p(id).hires[0].tests, "a draft, not an agent");
    t.app.projects.get_mut(id).unwrap().hires.clear();
    t.set(other, |a| a.role = "Reviewer".into());
    let f = t.app.fits(t.p(id));
    assert_eq!(f[0].fix, Fix::Test(other));
    t.app.mend_fit(id, &f[0]);
    assert!(t.p(id).items.iter().all(|i| i.tester == other), "{:?}", t.p(id).items);
    // reading only isn't testing: a researcher is right for that
    let p = t.app.projects.get_mut(id).unwrap();
    p.items.iter_mut().for_each(|i| {
        i.tester = te;
        i.by_reading = true;
    });
    assert!(t.app.fits(t.p(id)).is_empty());
}

#[test]
fn testing_your_own_work_and_building_blind_are_said_three_at_most() {
    let mut t = team("fit-own");
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.plan(id);
    let b = t.build;
    t.set(b, |a| {
        a.web = false;
        a.model = "claude-haiku-5-5".into();
    });
    let p = t.app.projects.get_mut(id).unwrap();
    p.items.iter_mut().filter(|i| i.full).for_each(|i| i.tester = b);
    p.item_mut(1).unwrap().test = "Compare it with https://shelf.example.com".into();
    let te = t.test;
    t.set(te, |a| a.role = "Researcher".into());
    let f = t.app.fits(t.p(id));
    assert_eq!(f.len(), SHOWN, "{f:?}");
    assert!(f[0].text.contains("light model") && f[1].text.contains("built itself"), "{f:?}");
    assert_eq!(f.iter().filter(|x| x.agent == b && x.text.contains("isn't what it's for")).count(), 0, "one remark about its testing is enough");
    t.app.keep_fit(id, &f[0].key);
    t.app.keep_fit(id, &f[1].key);
    let f = t.app.fits(t.p(id));
    let web = f.iter().find(|x| x.fix == Fix::Browser).expect("then the next one shows");
    t.app.mend_fit(id, web);
    assert!(t.app.agent_by_id(b).unwrap().web);
}

// ------------------------------------------------------------ results

const LOOK: &str = "{\"result\": \"needs_person\", \"needs_person\": [{\"title\": \"Look at your own shelf\", \"kind\": \"look\", \"tell\": \"The number at the top\", \"steps\": [\"Open it\"]}]}";

fn asked(tag: &str) -> (Team, u64, Ask) {
    let (mut t, id) = started(tag);
    t.builds(id, 1, &[("work/index.html", "one")]);
    let j = t.p(id).work_job.clone().unwrap();
    t.end(&j, LOOK, None);
    let a = t.open(id)[0].clone();
    (t, id, a)
}

#[test]
fn look_and_tell_cant_be_closed_empty_and_the_words_arrive_as_written() {
    let (mut t, id, a) = asked("tell");
    assert_eq!(a.wish, Wish::Look("The number at the top".into()));
    assert!(std::fs::read_to_string(t.p(id).folder.join("needs-you.md")).unwrap().contains("The number at the top"));
    assert!(t.app.answer_ask(id, a.id, Reply::Done, "  ").is_err());
    assert_eq!(t.open(id).len(), 1, "still open");
    // a picture is copied in, and named in the answer
    let pic = t.dir.join("my shelf.png");
    std::fs::write(&pic, "png").unwrap();
    let mut page = crate::projects_ui::Page::default();
    crate::projects_board::attach_to(&mut t.app, &mut page, id, a.id, &pic);
    let rel = page.words[&a.id].trim_start_matches("(See ").trim_end_matches(')').to_string();
    assert!(t.p(id).folder.join(&rel).is_file() && pic.is_file(), "{rel}");
    std::fs::write(t.dir.join("server.key"), "k").unwrap();
    let before = page.words[&a.id].clone();
    let key = t.dir.join("server.key");
    crate::projects_board::attach_to(&mut t.app, &mut page, id, a.id, &key);
    assert_eq!(page.words[&a.id], before, "a key isn't sent along");
    let words = format!("It says 147, in GREY, and \u{201c}more\u{201d} below {}", page.words[&a.id]);
    t.app.answer_ask(id, a.id, Reply::Done, &words).unwrap();
    t.app.tick_projects();
    assert!(t.asked_of(id).contains(&words), "the tester");
    let j = t.p(id).work_job.clone().unwrap();
    t.end(&j, "{\"result\": \"not_working\", \"problems\": [\"It shows 6\"]}", None);
    assert!(t.asked_of(id).contains(&words), "the builder");
    t.app.project_say(id, "How is it going?");
    t.app.tick_projects();
    assert!(t.chief_heard(id).contains(&words), "the chief");
}

#[test]
fn i_couldnt_gives_the_chief_a_turn_and_the_same_card_never_comes_back() {
    let (mut t, id, a) = asked("couldnt");
    t.app.answer_ask(id, a.id, Reply::Couldnt, "I have no account there").unwrap();
    assert!(t.p(id).asks[0].answer.as_deref().unwrap().starts_with(COULDNT));
    t.app.tick_projects();
    let x = t.p(id).item(1).unwrap();
    assert!(x.with_chief && x.st == St::Built && x.tries == 0, "neither passed nor failed");
    assert!(t.p(id).work_job.is_none(), "the same test isn't simply run again");
    assert!(t.chief_heard(id).contains("I have no account there") && t.chief_heard(id).contains("find another way"));
    // a restart in between loses nothing
    let saved = serde_json::to_string(t.p(id)).unwrap();
    assert!(serde_json::from_str::<Project>(&saved).unwrap().item(1).unwrap().with_chief);
    t.chief_says(id, "{\"reply\": \"We'll use a stand-in shelf.\", \"fix\": [{\"n\": 1, \"what\": \"Make a stand-in shelf with 147 mugs and use that\"}]}");
    assert!(!t.p(id).item(1).unwrap().with_chief);
    assert_eq!(t.p(id).work_job.as_ref().unwrap().kind, JobKind::Build(1));
    assert!(t.asked_of(id).contains("stand-in shelf") && t.asked_of(id).contains("couldn't do this"));
    // asked again, in nearly the same words
    t.builds(id, 1, &[("work/index.html", "two")]);
    let j = t.p(id).work_job.clone().unwrap();
    t.end(&j, &LOOK.replace("Look at your own shelf", "look at your own shelf"), None);
    let o = t.open(id);
    assert!(o.len() == 1 && o[0].kind == AskKind::Stuck && o[0].why.contains("couldn't do"), "{o:?}");
}

#[test]
fn a_plain_to_do_keeps_done_and_old_requests_still_open() {
    let (mut t, id) = started("plain");
    t.builds(id, 1, &[("work/index.html", "one")]);
    let j = t.p(id).work_job.clone().unwrap();
    t.end(&j, "{\"result\": \"needs_person\", \"needs_person\": [{\"title\": \"Open an account\", \"steps\": [\"Go\"]}]}", None);
    let a = t.open(id)[0].clone();
    assert_eq!(a.wish, Wish::Do);
    let mut v = serde_json::to_value(t.p(id)).unwrap();
    for x in v["asks"].as_array_mut().unwrap() {
        x.as_object_mut().unwrap().remove("wish");
    }
    v.as_object_mut().unwrap().remove("fit_ok");
    v["items"].as_array_mut().unwrap().iter_mut().for_each(|i| {
        i.as_object_mut().unwrap().remove("with_chief");
    });
    let old: Project = serde_json::from_value(v).unwrap();
    assert_eq!(old.asks[0].wish, Wish::Do);
    t.app.answer_ask(id, a.id, Reply::Done, "").unwrap();
    // an agent that forgets the kind gets it from its own words
    let y = yours_of(&json!({"title": "Open the page and tell me how many there are"})).unwrap();
    assert!(matches!(y.wish, Wish::Look(_)));
    assert_eq!(yours_of(&json!({"title": "Paste the key", "kind": "give"})).unwrap().wish, Wish::Give);
}

// ------------------------------------------------------------ sign-ins

/// Line 1 is being built, and its agent's browser is at a sign-in.
fn at_the_door(tag: &str) -> (Team, u64, std::sync::mpsc::Receiver<Result<String, String>>) {
    let (mut t, id) = started(tag);
    let b = t.build;
    t.set(b, |a| a.web = true);
    t.app.runs.insert(b, (crate::engines::Run::scripted_open(Vec::new()), 0));
    t.app.browser_runs.insert(b);
    t.app.focused = false;
    let (call, rx) = crate::bridge::Call::test("ask_person_to_sign_in", json!({"site": "https://shelf.example.com/login", "why": "To see it"}));
    assert!(t.app.browser_call(b, call).is_none());
    t.app.tick_projects();
    (t, id, rx)
}

#[test]
fn a_sign_in_is_on_the_project_page_and_one_answer_settles_both_places() {
    let (mut t, id, rx) = at_the_door("door");
    let w = t.p(id).waiting.clone();
    assert!(w.len() == 1 && w[0].agent == t.build && w[0].site == "shelf.example.com" && w[0].line == Some(1), "{w:?}");
    let left = w[0].until - crate::mail::now_secs();
    assert!((880..=900).contains(&left), "{left}");
    assert_eq!((t.p(id).needs(), t.shown(id, 1)), (1, Shown::NeedsYou));
    assert!(crate::projects_ui::doing(t.p(id), t.build).contains("sign in"));
    let cards = t.app.needs_count();
    assert!(cards >= 1 && crate::macmenu::waiting_for_you(&t.app) == cards, "one request counts once, though two places show it");
    assert_eq!(t.app.banners.last().unwrap().target, Some(crate::notify::Target::Project(id)), "its notice opens the project");
    let b = t.build;
    t.app.answer_browser_ask(b, w[0].card, Choice::SignedIn);
    assert_eq!(rx.try_recv().unwrap(), Ok("signed in".into()));
    t.app.tick_projects();
    assert!(t.p(id).waiting.is_empty() && t.p(id).needs() == 0 && t.shown(id, 1) == Shown::Building);
    let m = t.app.agent_by_id(b).unwrap();
    assert!(matches!(m.parts.get(&w[0].card), Some(MsgPart::BrowserAsk(x)) if x.outcome.as_deref() == Some("Signed in")), "the chat's card is settled too");
}

#[test]
fn a_missed_sign_in_stays_until_its_done_or_left() {
    let (mut t, id, rx) = at_the_door("late");
    t.app.browser_waits[0].until = std::time::Instant::now();
    t.app.tick_browser();
    assert!(rx.try_recv().unwrap().unwrap().starts_with("timed out"), "the agent goes on");
    t.app.tick_projects();
    let m = t.p(id).missed().next().cloned().expect("it's kept");
    assert!(m.found == Found::Person && m.items == [1] && matches!(&m.need, Need::Page { url, .. } if url == "https://shelf.example.com/"));
    assert!(t.p(id).waiting.is_empty() && t.p(id).needs() == 1);
    assert!(t.p(id).talk.iter().any(|l| l.text.contains("went on without it")));
    // it's still there after a restart
    let back: Project = serde_json::from_str(&serde_json::to_string(t.p(id)).unwrap()).unwrap();
    assert!(back.missed().count() == 1 && back.waiting.is_empty());
    // missed twice is still one card
    let b = t.build;
    t.app.sign_in_missed(b, "shelf.example.com");
    assert_eq!(t.p(id).missed().count(), 1);
    t.app.without_sign_in(id, m.id);
    assert_eq!(t.p(id).needs(), 0);
}

#[test]
fn stopping_the_step_takes_the_request_away_everywhere() {
    let (mut t, id, rx) = at_the_door("stop");
    t.app.stop_step_now(id);
    t.app.tick_browser();
    assert!(rx.try_recv().unwrap().unwrap_err().contains("Cancelled"));
    t.app.pause_project(id);
    t.app.tick_projects();
    assert!(t.p(id).waiting.is_empty() && t.p(id).missed().count() == 0 && t.p(id).needs() == 0);
    // skipping it on purpose leaves nothing behind either
    let (mut t, id, _rx) = at_the_door("skip");
    let (b, card) = (t.build, t.p(id).waiting[0].card);
    t.app.answer_browser_ask(b, card, Choice::Skip);
    t.app.tick_projects();
    assert_eq!(t.p(id).needs(), 0);
}

// ------------------------------------------------------------ the stand-in project

/// The person can't do what the tester asks, and says so every time. The
/// chief finds another way once, or never.
fn play(tag: &str, chief_helps: bool) -> (Team, u64, usize, usize) {
    let (mut t, id) = started(tag);
    let (mut steps, mut cards) = (0, 0);
    while steps < 30 {
        t.app.tick_projects();
        if t.p(id).state == State::Reporting || t.open(id).iter().any(|a| a.kind == AskKind::Stuck) {
            return (t, id, steps, cards);
        }
        if t.p(id).chief_job.is_some() {
            let fix = if chief_helps { "[{\"n\": 1, \"what\": \"Use a stand-in shelf\"}]" } else { "[]" };
            t.chief_says(id, &format!("{{\"reply\": \"I see.\", \"fix\": {fix}}}"));
            continue;
        }
        let Some(j) = t.p(id).work_job.clone() else {
            let a = t.open(id).first().cloned().expect("it works or it asks");
            cards += 1;
            let r = if a.kind == AskKind::Do { Reply::Couldnt } else { Reply::Done };
            t.app.answer_ask(id, a.id, r, "").unwrap();
            continue;
        };
        steps += 1;
        match j.kind {
            JobKind::Build(n) => {
                let way = if t.asked_of(id).contains("stand-in shelf") { "stand-in" } else { "real" };
                t.writes(id, &[(&format!("work/p{n}.js"), &format!("{way} {steps}"))]);
                t.end(&j, "{\"done\": true, \"made\": \"a part\"}", None);
            }
            JobKind::Test(1) if !std::fs::read_to_string(t.p(id).folder.join("work/p1.js")).unwrap().contains("stand-in") => t.end(&j, LOOK, None),
            JobKind::Test(n) => t.tests_ok(id, n),
            _ => unreachable!(),
        }
    }
    panic!("30 steps and no end: {:?}", t.p(id).items);
}

#[test]
fn a_stand_in_project_the_person_cant_help_ends_in_proven_work_or_one_question() {
    let (t, id, steps, cards) = play("play-couldnt", true);
    assert!(t.p(id).all_proven() && steps <= 9, "{steps}");
    assert_eq!(cards, 1, "the request came once");
    let (t, id, steps, cards) = play("play-couldnt-no", false);
    assert!(t.open(id).iter().filter(|a| !a.beside && a.kind != AskKind::Look).count() == 1 && cards == 1 && steps <= 4, "{steps} {cards} {:?}", t.open(id));
}
