//! Stages: the riskiest part first, and nothing later before it's proven.

use crate::project_run::Reply;
use crate::project_stages::*;
use crate::projects::*;
use crate::projects_tests::*;

/// A plan with these lines per stage, each after nothing.
fn staged(t: &Team, sizes: &[usize]) -> String {
    let (b, te) = (t.h(t.build), t.h(t.test));
    let mut items = Vec::new();
    for (s, n) in sizes.iter().enumerate() {
        for k in 0..*n {
            items.push(format!("{{\"text\": \"Part {}{} works\", \"test\": \"Use it\", \"stage\": {}, \"builder\": \"{b}\", \"tester\": \"{te}\"}}", (b'a' + s as u8) as char, k + 1, s + 1));
        }
    }
    let names: Vec<String> = (1..=sizes.len()).map(|s| format!("{{\"proves\": \"Piece {s} stands\"}}")).collect();
    format!("{{\"items\": [{}], \"stages\": [{}], \"team\": [{{\"agent\": \"{b}\", \"builds\": true}}, {{\"agent\": \"{te}\", \"tests\": true}}]}}", items.join(", "), names.join(", "))
}

fn planned(tag: &str, sizes: &[usize]) -> (Team, u64) {
    let mut t = team(tag);
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.chief_says(id, "{}");
    let plan = staged(&t, sizes);
    t.chief_says(id, &plan);
    (t, id)
}
fn running(tag: &str, sizes: &[usize]) -> (Team, u64) {
    let (mut t, id) = planned(tag, sizes);
    t.app.approve_project(id).unwrap();
    t.app.tick_projects();
    (t, id)
}
impl Team {
    fn job(&self, id: u64) -> Option<JobKind> {
        self.p(id).work_job.as_ref().map(|j| j.kind)
    }
    fn proves(&mut self, id: u64, n: u32) {
        let f = format!("work/p{n}.js");
        self.builds(id, n, &[(&f, "1")]);
        self.tests_ok(id, n);
    }
    fn said_to_chief(&self, id: u64) -> String {
        let j = self.p(id).chief_job.clone().expect("the chief has a job");
        self.app.agent_by_id(j.agent).unwrap().prompts[&j.qid].clone()
    }
    fn change(&mut self, id: u64, c: Change) {
        self.app.projects.get_mut(id).unwrap().change = Some(c);
        self.app.answer_change(id, true);
        self.app.tick_projects();
    }
}

#[test]
fn a_stage_starts_by_itself_once_the_one_before_it_is_proven_and_not_sooner() {
    let (mut t, id) = running("st-order", &[2, 2]);
    let p = t.p(id);
    assert_eq!(p.stages.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Piece 1 stands", "Piece 2 stands"]);
    assert_eq!(p.items.iter().map(|i| i.stage).collect::<Vec<_>>(), [1, 1, 2, 2, 2], "the full run is in the last");
    assert!(p.item(2).unwrap().early, "the first look comes with the first piece");
    assert!(std::fs::read_to_string(p.folder.join("plan.md")).unwrap().contains("### Stage 2: Piece 2 stands"));
    assert!(t.asked_of(id).contains("Stage 1 of 2") && t.asked_of(id).contains("Don't build ahead"));
    // line 1 needs the person: line 2 goes on, stage 2 doesn't
    let j = t.p(id).work_job.clone().unwrap();
    t.end(&j, "{\"done\": false, \"needs_person\": [{\"title\": \"Open an account\", \"steps\": [\"Go\"]}]}", None);
    t.proves(id, 2);
    assert_eq!(t.job(id), None, "nothing later starts while line 1 is open");
    assert_eq!((t.shown(id, 1), t.shown(id, 3)), (Shown::NeedsYou, Shown::WaitingOnYou));
    assert_eq!(t.p(id).behind(&[1]), 4, "itself, both of stage 2 and the full run");
    let a = t.open(id).into_iter().find(|a| a.kind == AskKind::Do).unwrap().id;
    t.app.answer_ask(id, a, Reply::Done, "").unwrap();
    t.app.tick_projects();
    t.proves(id, 1);
    // no yes needed: it was in the plan
    assert_eq!((t.p(id).stage, t.job(id)), (2, Some(JobKind::Build(3))));
    assert!(t.p(id).talk.iter().any(|l| l.text.contains("Stage 1 is proven") && l.text.contains("Piece 2 stands")));
}

#[test]
fn dropping_or_changing_a_line_never_starts_later_work_early() {
    let (mut t, id) = running("st-drop", &[2, 1]);
    t.change(id, Change { remove: vec![1], ..Default::default() });
    assert_eq!(t.job(id), Some(JobKind::Build(2)), "the other line of stage 1");
    t.proves(id, 2);
    assert_eq!(t.job(id), Some(JobKind::Build(3)));
    // a changed line of stage 1 while stage 2 runs: what's in hand goes on,
    // and nothing new starts before it's proven again
    let (mut t, id) = running("st-edit", &[1, 2]);
    t.proves(id, 1);
    assert_eq!(t.job(id), Some(JobKind::Build(2)));
    t.change(id, Change { edit: vec![(1, "Part a1 works twice".into(), String::new())], ..Default::default() });
    t.proves(id, 2);
    assert_eq!(t.job(id), Some(JobKind::Build(1)), "not line 3");
    assert_eq!(t.p(id).item(3).unwrap().st, St::Todo);
    t.proves(id, 1);
    assert_eq!(t.job(id), Some(JobKind::Build(3)));
    // the same for a line added to stage 1
    let (mut t, id) = running("st-add", &[1, 2]);
    t.proves(id, 1);
    let (b, te) = (t.build, t.test);
    t.change(id, Change { add: vec![Item { text: "Also this".into(), stage: 1, builder: b, tester: te, ..Default::default() }], ..Default::default() });
    let new = t.p(id).items.iter().find(|i| i.text == "Also this").unwrap().n;
    assert_eq!(t.p(id).items[1].n, new, "it stands with its stage");
    t.proves(id, 2);
    assert_eq!(t.job(id), Some(JobKind::Build(new)));
}

#[test]
fn a_reworded_choice_of_the_persons_holds_later_work_until_they_judge_it_again() {
    let (mut t, id) = planned("st-judge", &[1, 2]);
    t.app.projects.get_mut(id).unwrap().item_mut(1).unwrap().judge = true;
    t.app.approve_project(id).unwrap();
    t.app.tick_projects();
    t.builds(id, 1, &[("work/a.js", "1")]);
    let a = t.open(id)[0].id;
    t.app.answer_ask(id, a, Reply::Yes, "").unwrap();
    t.app.tick_projects();
    assert_eq!(t.job(id), Some(JobKind::Build(2)));
    t.change(id, Change { edit: vec![(1, "It looks like mine".into(), String::new())], ..Default::default() });
    t.proves(id, 2);
    t.builds(id, 1, &[("work/a.js", "2")]);
    assert_eq!(t.job(id), None, "they haven't said yes to the new words");
    assert_eq!(t.p(id).item(3).unwrap().st, St::Todo);
}

#[test]
fn a_file_changed_later_doesnt_close_a_stage_but_is_tested_before_the_next_one() {
    let (mut t, id) = running("st-recheck", &[1, 2, 1]);
    t.proves(id, 1);
    t.builds(id, 2, &[("work/p1.js", "changed"), ("work/p2.js", "1")]);
    assert_eq!(t.shown(id, 1), Shown::Recheck);
    t.tests_ok(id, 2);
    assert_eq!(t.job(id), Some(JobKind::Build(3)), "the stage that runs goes on");
    t.builds(id, 3, &[("work/p3.js", "1")]);
    t.tests_ok(id, 3);
    assert_eq!((t.job(id), t.p(id).stage), (Some(JobKind::Test(1)), 2), "stage 3 waits for that test");
    t.tests_ok(id, 1);
    assert_eq!((t.job(id), t.p(id).stage), (Some(JobKind::Build(4)), 3));
}

#[test]
fn a_stage_with_nothing_left_in_it_asks_once_before_the_next_one() {
    let (mut t, id) = running("st-empty", &[1, 2]);
    t.change(id, Change { remove: vec![1], ..Default::default() });
    for _ in 0..3 {
        t.app.tick_projects();
    }
    let a = t.open(id);
    assert_eq!((a.len(), a[0].kind.clone(), t.job(id)), (1, AskKind::Stage(1), None), "{a:?}");
    // something else in its place, and the question is gone
    let (b, te) = (t.build, t.test);
    t.change(id, Change { add: vec![Item { text: "Smaller".into(), stage: 1, builder: b, tester: te, ..Default::default() }], ..Default::default() });
    assert!(t.open(id).is_empty() && t.job(id) == Some(JobKind::Build(5)), "{:?} {:?}", t.open(id), t.job(id));
    let (mut t, id) = running("st-empty-go", &[1, 2]);
    t.change(id, Change { remove: vec![1], ..Default::default() });
    let a = t.open(id)[0].id;
    t.app.answer_ask(id, a, Reply::Yes, "").unwrap();
    t.app.tick_projects();
    assert_eq!(t.job(id), Some(JobKind::Build(2)));
}

#[test]
fn only_the_person_starts_a_stage_early_and_the_open_line_stays_on_the_list() {
    let (mut t, id) = running("st-ahead", &[1, 1]);
    let j = t.p(id).work_job.clone().unwrap();
    t.end(&j, "{\"done\": false, \"needs_person\": [{\"title\": \"Open an account\", \"steps\": [\"Go\"]}]}", None);
    assert!(t.job(id).is_none() && t.p(id).stage_holds());
    t.app.go_on_without_stage(id);
    t.app.tick_projects();
    assert_eq!((t.job(id), t.p(id).stage), (Some(JobKind::Build(2)), 2));
    t.proves(id, 2);
    assert!(t.job(id).is_none(), "the full run still needs line 1");
    assert_eq!(t.p(id).counted(), 3);
    assert!(std::fs::read_to_string(t.p(id).folder.join("plan.md")).unwrap().contains("before stage 1 was proven"));
}

#[test]
fn a_big_plan_goes_back_twice_and_is_then_split_by_rookery() {
    let mut t = team("st-big");
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.chief_says(id, "{}");
    let big = staged(&t, &[14]);
    for k in 1..=RESEND {
        t.chief_says(id, &big);
        assert_eq!((t.p(id).state, t.p(id).resent), (State::Planning, k), "the person doesn't see it yet");
        let said = t.said_to_chief(id);
        assert!(said.contains("Stage 1 has 14 items") && said.contains("Part a9 works") && !said.contains("What the person wants changed"), "{said}");
    }
    t.chief_says(id, &big);
    let p = t.p(id);
    assert_eq!(p.state, State::Plan);
    let sizes: Vec<usize> = (1..=p.stages.len() as u32).map(|s| p.stage_lines(s).filter(|i| !i.full).count()).collect();
    assert_eq!(sizes, [3, 6, 5]);
    assert!(p.items.windows(2).all(|w| w[0].stage <= w[1].stage));
    assert!((1..=3).all(|s| !p.stage_name(s).is_empty()));
    // a good answer the second time is taken as it is
    let mut t = team("st-big2");
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.chief_says(id, "{}");
    t.chief_says(id, &staged(&t, &[9]));
    t.chief_says(id, &staged(&t, &[2, 6, 1]));
    assert_eq!((t.p(id).state, t.p(id).stages.len()), (State::Plan, 3));
}

#[test]
fn a_line_that_holds_many_things_goes_back_to_the_chief() {
    assert!(holds_many("The page opens on a phone. The basket keeps its mugs. A card can pay for them. The email arrives in time."));
    assert!(holds_many("It reads well in Swedish, Danish, Finnish, German, French, Dutch, Polish, Czech, Greek, Irish, Welsh, Basque, Catalan and Maltese"));
    assert!(!holds_many("Every order sends an email with the name, the address, the mugs, the price and the date within a minute."));
    let mut t = team("st-many");
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.chief_says(id, "{}");
    let plan = staged(&t, &[1]).replace("Part a1 works", "The page opens at once; the basket keeps its mugs; a card pays for them; the email arrives in time");
    t.chief_says(id, &plan);
    assert_eq!(t.p(id).state, State::Planning);
    assert!(t.said_to_chief(id).contains("Item 1 holds many things at once"));
}

#[test]
fn new_lines_in_a_change_go_last_and_a_full_stage_makes_another() {
    let (mut t, id) = running("st-place", &[1, 5]);
    t.app.project_say(id, "Add three things");
    t.app.tick_projects();
    assert!(t.said_to_chief(id).contains("\"stage\""));
    let b = t.h(t.build);
    let add = |s: &str| format!("{{\"text\": \"New {s}\", \"builder\": \"{b}\"}}");
    let early = format!("{{\"text\": \"New d\", \"builder\": \"{b}\", \"stage\": 1, \"after\": [3]}}");
    t.chief_says(id, &format!("{{\"reply\": \"Yes.\", \"change\": {{\"why\": \"more\", \"add\": [{}, {}, {}, {early}], \"stages\": [\"The extras work\"]}}}}", add("a"), add("b"), add("c")));
    let c = t.p(id).change.clone().unwrap();
    assert_eq!(c.add.iter().map(|i| i.stage).collect::<Vec<_>>(), [2, 3, 3, 3], "never before a line it comes after");
    t.app.answer_change(id, true);
    let p = t.p(id);
    assert_eq!((p.stages.len(), p.stage_name(3).as_str(), p.items.last().unwrap().stage), (3, "The extras work", 3));
    assert!(p.items.windows(2).all(|w| w[0].stage <= w[1].stage));
}

#[test]
fn a_stage_isnt_left_empty_when_its_lines_are_taken_off_the_plan() {
    let (mut t, id) = planned("st-tidy", &[1, 2, 1]);
    let p = t.app.projects.get_mut(id).unwrap();
    p.items.retain(|i| i.stage != 2);
    p.tidy_stages();
    assert_eq!((p.stages.len(), p.stage_name(2)), (2, "Piece 3 stands".to_string()));
    assert_eq!(p.items.iter().map(|i| i.stage).collect::<Vec<_>>(), [1, 2, 2]);
}

/// The same project without anything that came with stages and tries.
fn as_before(p: &Project) -> Project {
    let mut v = serde_json::to_value(p).unwrap();
    let o = v.as_object_mut().unwrap();
    for k in ["stages", "stage", "resent", "wants", "trials", "wrote", "try_job", "commands_said"] {
        assert!(o.remove(k).is_some(), "{k}");
    }
    for i in o["items"].as_array_mut().unwrap() {
        i.as_object_mut().unwrap().remove("stage");
    }
    serde_json::from_value(v).unwrap()
}

#[test]
fn an_old_project_opens_and_runs_as_it_did() {
    let (mut t, id) = running("st-old", &[2, 2]);
    let old = as_before(t.p(id));
    let i = t.app.projects.list.iter().position(|p| p.id == id).unwrap();
    t.app.projects.list[i] = old;
    assert!(!t.p(id).staged() && t.p(id).stages.is_empty());
    let j = t.p(id).work_job.clone().unwrap();
    t.end(&j, "{\"done\": false, \"needs_person\": [{\"title\": \"Open an account\", \"steps\": [\"Go\"]}]}", None);
    // the rest carries on, as it always did
    for n in 2..=4 {
        t.proves(id, n);
    }
    assert_eq!(t.p(id).proven(), 3);
    // a refused command still comes as a card, since nobody was asked before
    let a = t.open(id).into_iter().find(|a| a.kind == AskKind::Do).unwrap().id;
    t.app.answer_ask(id, a, Reply::Done, "").unwrap();
    t.app.tick_projects();
    let j = t.p(id).work_job.clone().unwrap();
    assert_eq!(j.kind, JobKind::Build(1));
    t.app.projects.asked(j.qid, "Run a command".into(), "npm test".into(), "Bash(npm test)".into());
    t.end(&j, "{\"done\": false}", None);
    assert!(t.open(id).iter().any(|a| matches!(a.kind, AskKind::Allow { .. })), "{:?}", t.open(id));
    // and lines added to it have no stage
    t.change(id, Change { add: vec![Item { text: "One more".into(), ..Default::default() }], ..Default::default() });
    assert!(t.p(id).items.iter().all(|i| i.stage == 0) && t.p(id).stages.is_empty());
}
