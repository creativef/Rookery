//! Projects from goal to report, with runs ended by hand (as nightshift's
//! tests do) and, once, with the stand-in `claude` that prints a recording.

use std::path::PathBuf;

use crate::model::*;
use crate::project_run::{Fill, Reply, Start};
use crate::projects::*;
use crate::providers::Provider;

pub(crate) struct Team {
    pub app: App,
    pub chief: u64,
    pub build: u64,
    pub test: u64,
    pub dir: PathBuf,
}

pub(crate) fn team(tag: &str) -> Team {
    let dir = std::env::temp_dir().join(format!("rookery-proj-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    crate::project_files::TEST_ROOT.with(|r| *r.borrow_mut() = Some(dir.join("made")));
    crate::changes::set_root(dir.join("snapshots"));
    let mut app = App::demo();
    app.show_placeholders = false;
    // commands_off_tests look for themselves
    app.tool_tries.off.says = Some(Ok(()));
    let mut ids = Vec::new();
    for (i, role) in [(0, "Chief of staff"), (1, "Builder"), (2, "Tester")] {
        let a = &mut app.agents[i];
        a.provider = Provider::Claude;
        a.model = "sonnet".into();
        a.role = role.into();
        a.queue.clear();
        a.messages.clear();
        a.session = SessionState::Ready;
        ids.push(a.id);
    }
    app.agents.truncate(4);
    app.agents[3].model = "sonnet".into();
    Team { app, chief: ids[0], build: ids[1], test: ids[2], dir }
}

pub(crate) fn start(t: &mut Team, check: CheckIn) -> u64 {
    let s = Start { name: "Mug shop".into(), goal: "A small shop for my mugs".into(), chief: t.chief, mode: Mode::Chief, picked: Vec::new(), check, max_usd: 25.0, folder: None, inputs: Vec::new() };
    t.app.start_project(s).unwrap()
}

impl Team {
    pub fn p(&self, id: u64) -> &Project {
        self.app.projects.get(id).unwrap()
    }
    pub fn h(&self, id: u64) -> String {
        format!("@{}", self.app.agent_by_id(id).unwrap().handle.trim_start_matches('@'))
    }
    /// The job in hand ends with this answer, as a run would end it.
    pub fn end(&mut self, j: &Job, text: &str, error: Option<&str>) {
        let o = self.app.flow_jobs.get_mut(&j.qid).expect("the job is owed an answer");
        o.done = true;
        o.text = text.into();
        o.error = error.map(String::from);
        for a in &mut self.app.agents {
            for q in a.queue.iter_mut().filter(|q| q.id == j.qid) {
                q.state = QueueState::Done;
            }
        }
        self.app.job_costs.push(crate::spend::JobCost { job: j.qid, agent_id: j.agent, cost: 0.25, tokens: 1000, ..Default::default() });
        self.app.tick_projects();
    }
    pub fn chief_says(&mut self, id: u64, text: &str) {
        let j = self.p(id).chief_job.clone().expect("the chief has a job");
        self.end(&j, text, None);
    }
    /// Write files as the running step would, with a safety copy around it.
    pub fn writes(&mut self, id: u64, files: &[(&str, &str)]) {
        let j = self.p(id).work_job.clone().expect("a step runs");
        let folder = self.p(id).folder.clone();
        crate::changes::begin(j.agent, j.qid, &folder, 20);
        for (f, t) in files {
            let p = folder.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        }
        self.app.changes_done(j.agent, Some(id));
    }
    pub fn builds(&mut self, id: u64, n: u32, files: &[(&str, &str)]) {
        let j = self.p(id).work_job.clone().expect("a step runs");
        assert_eq!(j.kind, JobKind::Build(n));
        assert_ne!(j.agent, self.chief, "the chief builds nothing");
        self.writes(id, files);
        self.end(&j, "Made it.\n{\"done\": true, \"made\": \"the page\", \"open\": \"work/index.html\"}", None);
    }
    pub fn tests_ok(&mut self, id: u64, n: u32) {
        let j = self.p(id).work_job.clone().expect("a step runs");
        assert_eq!(j.kind, JobKind::Test(n));
        self.app.projects.did(j.qid, "c1".into(), "Bash".into(), "node check.js".into());
        self.app.projects.got(j.qid, "c1", false, "loaded index.html\n8 of 8 mugs shown\n".into());
        self.end(&j, "{\"result\": \"works\", \"checks\": [{\"did\": \"Counted the mugs.\", \"saw\": \"All there.\", \"quote\": \"8 of 8 mugs shown\"}]}", None);
    }
    pub fn plan(&mut self, id: u64) {
        self.chief_says(id, "{\"questions\": []}");
        let (b, t) = (self.h(self.build), self.h(self.test));
        let plan = format!("Here it is:\n```json\n{{\"items\": [{{\"text\": \"The page opens\", \"test\": \"Open it\", \"early\": true, \"builder\": \"{b}\", \"tester\": \"{t}\"}}, {{\"text\": \"8 mugs show\", \"test\": \"Count them\", \"builder\": \"{b}\", \"tester\": \"{t}\", \"after\": [1]}}], \"team\": [{{\"agent\": \"{b}\", \"job\": \"Builds the shop\", \"builds\": true}}, {{\"agent\": \"{t}\", \"job\": \"Tests, and builds nothing\", \"tests\": true}}], \"yours\": []}}\n```");
        self.chief_says(id, &plan);
        assert_eq!(self.p(id).state, State::Plan, "{:?}", self.p(id).trouble);
    }
    /// The engine being tried gives its one word.
    pub fn answers(&mut self, id: u64) {
        let j = self.p(id).try_job.clone().expect("an engine is being tried");
        self.end(&j, "ready", None);
    }
    pub fn shown(&self, id: u64, n: u32) -> Shown {
        let p = self.p(id);
        p.shown(p.item(n).unwrap())
    }
    pub fn open(&self, id: u64) -> Vec<Ask> {
        self.p(id).open_asks().cloned().collect()
    }
}

#[test]
fn a_goal_becomes_a_proven_project_with_a_report() {
    let mut t = team("whole");
    let id = start(&mut t, CheckIn::Milestones);
    assert_eq!(t.p(id).state, State::Reading);
    t.chief_says(id, "{\"questions\": [{\"text\": \"Where do you deliver?\", \"options\": [\"Sweden\", \"Europe\"]}]}");
    assert_eq!(t.p(id).state, State::Questions);
    t.app.projects.get_mut(id).unwrap().questions[0].answer = "Sweden".into();
    t.app.questions_done(id);
    let (b, te) = (t.h(t.build), t.h(t.test));
    let j = t.p(id).chief_job.clone().unwrap();
    assert!(t.app.agent_by_id(t.chief).unwrap().prompts[&j.qid].contains("Where do you deliver? Sweden"));
    // the tester named as builder too: whoever builds can't test
    t.chief_says(id, &format!("{{\"items\": [{{\"text\": \"The page opens\", \"early\": true, \"builder\": \"{b}\", \"tester\": \"{b}\"}}, {{\"text\": \"8 mugs show\", \"builder\": \"{b}\", \"tester\": \"{te}\", \"after\": [1]}}], \"team\": [{{\"agent\": \"{b}\", \"job\": \"Builds\", \"builds\": true}}, {{\"agent\": \"{te}\", \"job\": \"Tests\", \"tests\": true}}]}}"));
    let p = t.p(id);
    assert_eq!(p.state, State::Plan);
    assert!(p.items.iter().all(|i| i.tester == t.test && i.builder == t.build), "{:?}", p.items);
    assert_eq!(p.items.len(), 3, "one full run is always the last line");
    assert!(p.items[2].full);
    assert!(p.folder.join("plan.md").exists());
    // nothing starts before the yes
    t.app.tick_projects();
    assert!(t.p(id).work_job.is_none());
    t.app.approve_project(id).unwrap();
    t.app.tick_projects();
    assert_eq!(t.shown(id, 1), Shown::Building);
    assert_eq!(t.shown(id, 2), Shown::NotStarted);
    t.builds(id, 1, &[("work/index.html", "<h1>Mugs</h1>")]);
    assert_eq!(t.p(id).proven(), 0, "built isn't proven");
    t.tests_ok(id, 1);
    assert_eq!(t.p(id).proven(), 1);
    // the first version waits for a look
    let ask = t.open(id);
    assert_eq!(ask.len(), 1);
    assert_eq!(ask[0].kind, AskKind::Look);
    assert_eq!(t.p(id).try_it, "work/index.html");
    assert!(t.p(id).work_job.is_none(), "it waits here");
    t.app.answer_ask(id, ask[0].id, Reply::Done, "").unwrap();
    t.app.tick_projects();
    t.builds(id, 2, &[("work/mugs.js", "8")]);
    t.tests_ok(id, 2);
    // the full run is only tested, by the tester
    let j = t.p(id).work_job.clone().unwrap();
    assert_eq!((j.kind, j.agent), (JobKind::Test(3), t.test));
    t.tests_ok(id, 3);
    assert_eq!(t.p(id).state, State::Reporting);
    t.chief_says(id, "{\"have\": \"A shop page with 8 mugs.\", \"left\": [{\"title\": \"Switch on real money\", \"why\": \"Only you can.\", \"steps\": [\"Open the account\"]}], \"untested\": [\"Old phones\"]}");
    let p = t.p(id);
    assert_eq!(p.state, State::Finished);
    assert_eq!(p.report.as_ref().unwrap().left.len(), 1);
    let r = std::fs::read_to_string(p.folder.join("report.md")).unwrap();
    assert!(r.contains("Old phones") && r.contains("Switch on real money"), "{r}");
    let proof = std::fs::read_to_string(p.folder.join(p.proof_name(2))).unwrap();
    assert!(proof.contains("node check.js") && proof.contains("8 of 8 mugs shown"), "{proof}");
    assert!((p.spent() - 0.25 * 8.0).abs() < 1e-9, "every job is on the books: {}", p.spent());
    // nothing of it landed in anyone's own chat
    assert!(t.app.agents.iter().all(|a| a.messages.is_empty() || a.id != t.build));
}

#[test]
fn a_testers_word_alone_proves_nothing() {
    let mut t = team("word");
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.plan(id);
    t.app.approve_project(id).unwrap();
    t.app.tick_projects();
    t.builds(id, 1, &[("work/index.html", "x")]);
    // it claims output that Rookery never saw
    let j = t.p(id).work_job.clone().unwrap();
    t.app.projects.did(j.qid, "a".into(), "Bash".into(), "echo 'all 9 tests passed'".into());
    t.app.projects.got(j.qid, "a", false, "all 9 tests passed\n".into());
    t.app.projects.did(j.qid, "b".into(), "Read".into(), "work/index.html".into());
    t.app.projects.got(j.qid, "b", false, "<h1>hello</h1>".into());
    let claim = |q: &str| format!("{{\"result\": \"works\", \"checks\": [{{\"did\": \"Ran it\", \"saw\": \"fine\", \"quote\": \"{q}\"}}]}}");
    t.end(&j, &claim("all 9 tests passed"), None);
    assert_eq!(t.p(id).proven(), 0, "words it printed itself are no proof");
    assert_eq!(t.p(id).item(1).unwrap().voids, 1);
    // tested again; now it only read the file
    let j = t.p(id).work_job.clone().unwrap();
    assert_eq!(j.kind, JobKind::Test(1));
    assert!(t.app.agent_by_id(j.agent).unwrap().prompts[&j.qid].contains("proved nothing"));
    t.app.projects.did(j.qid, "b".into(), "Read".into(), "work/index.html".into());
    t.app.projects.got(j.qid, "b", false, "<h1>hello</h1>".into());
    t.end(&j, &claim("<h1>hello</h1>"), None);
    assert_eq!(t.p(id).proven(), 0, "reading isn't using");
    // three empty tests come to the person
    let j = t.p(id).work_job.clone().unwrap();
    t.end(&j, "It works great!", None);
    let asks = t.open(id);
    assert!(asks.iter().any(|a| a.kind == AskKind::Stuck), "{asks:?}");
    assert_eq!(t.shown(id, 1), Shown::NeedsYou);
    assert_eq!(t.shown(id, 2), Shown::WaitingOnYou);
}

#[test]
fn a_tester_who_changes_the_work_proves_nothing() {
    let mut t = team("meddle");
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.plan(id);
    t.app.approve_project(id).unwrap();
    t.app.tick_projects();
    t.builds(id, 1, &[("work/index.html", "x")]);
    let j = t.p(id).work_job.clone().unwrap();
    t.app.projects.did(j.qid, "a".into(), "Bash".into(), "node t.js".into());
    t.app.projects.got(j.qid, "a", false, "ok 12".into());
    t.writes(id, &[("work/index.html", "fixed by the tester"), ("proof/shot.png", "p"), ("work/orders.db", "rows")]);
    t.end(&j, "{\"result\": \"works\", \"checks\": [{\"did\": \"a\", \"saw\": \"b\", \"quote\": \"ok 12\"}]}", None);
    assert_eq!(t.p(id).proven(), 0);
    assert!(t.p(id).outputs.contains(&"work/orders.db".to_string()), "what running it writes is noted");
    assert!(t.p(id).item(1).unwrap().problems[0].contains("changed the work"));
}

#[test]
fn a_later_change_takes_the_tick_off_until_its_tested_again() {
    let mut t = team("tick");
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.plan(id);
    t.app.approve_project(id).unwrap();
    t.app.tick_projects();
    t.builds(id, 1, &[("work/index.html", "one")]);
    t.tests_ok(id, 1);
    let look = t.open(id);
    assert!(!look[0].hold, "only when stuck: it doesn't stop for the look");
    assert_eq!(t.shown(id, 1), Shown::Proven);
    // the next line's builder also changes the page
    t.builds(id, 2, &[("work/index.html", "two"), ("work/mugs.js", "8")]);
    assert_eq!(t.shown(id, 1), Shown::Recheck);
    assert!(t.p(id).item(1).unwrap().problems[0].contains("work/index.html"));
    t.tests_ok(id, 2);
    // before the full run, the first line is tested again
    t.tests_ok(id, 1);
    t.tests_ok(id, 3);
    assert_eq!(t.p(id).proven(), 3);
    // a file only touched keeps its ticks; the person's own edit doesn't
    let page = t.p(id).folder.join("work/index.html");
    std::fs::write(&page, "two").unwrap();
    t.app.recheck(0, None);
    assert_eq!(t.p(id).proven(), 3);
    std::fs::write(&page, "mine").unwrap();
    t.app.recheck(0, None);
    assert_eq!(t.p(id).proven(), 0);
    assert!(t.p(id).latest().unwrap().text.contains("work/index.html"));
}

#[test]
fn three_failed_tests_come_to_the_person_who_can_give_it_to_someone_else() {
    let mut t = team("stuck");
    let other = t.app.agents[3].id;
    t.app.agents[3].provider = Provider::Claude;
    t.app.agents[3].queue.clear();
    t.app.agents[3].session = SessionState::Ready;
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.plan(id);
    t.app.projects.get_mut(id).unwrap().team.push(Member { agent: other, job: "Stands by".into(), builds: false, tests: false, mine: false });
    t.app.approve_project(id).unwrap();
    t.app.tick_projects();
    for k in 1..=3 {
        let j = t.p(id).work_job.clone().unwrap();
        if k > 1 {
            assert!(t.app.agent_by_id(j.agent).unwrap().prompts[&j.qid].contains("The page is blank"), "the builder hears what's wrong");
        }
        t.builds(id, 1, &[("work/index.html", &format!("try {k}"))]);
        let j = t.p(id).work_job.clone().unwrap();
        t.end(&j, "{\"result\": \"not_working\", \"problems\": [\"The page is blank\"]}", None);
    }
    let a = t.open(id);
    assert_eq!(a.len(), 1);
    assert_eq!(a[0].kind, AskKind::Stuck);
    assert!(t.p(id).work_job.is_none(), "nothing else can go on");
    t.app.answer_ask(id, a[0].id, Reply::GiveTo(other), "Try a plain page first").unwrap();
    t.app.tick_projects();
    let j = t.p(id).work_job.clone().unwrap();
    assert_eq!(j.agent, other);
    assert!(t.app.agent_by_id(other).unwrap().prompts[&j.qid].contains("Try a plain page first"));
    assert_eq!(t.p(id).item(1).unwrap().tester, t.test);
}

#[test]
fn it_stops_before_passing_the_limit_and_goes_on_with_more() {
    let mut t = team("money");
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.plan(id);
    t.app.projects.get_mut(id).unwrap().max_usd = 0.6;
    t.app.approve_project(id).unwrap();
    t.app.tick_projects();
    // the two chief jobs cost 0.50 already
    assert_eq!(t.p(id).state, State::Paused);
    assert!(matches!(t.p(id).pause, Some(Pause::Money { .. })));
    assert_eq!(t.p(id).needs(), 1);
    t.app.project_limit(id, 5.0);
    t.app.tick_projects();
    assert_eq!(t.p(id).state, State::Running);
    let j = t.p(id).work_job.clone().unwrap();
    assert!((t.app.job_budgets[&j.qid] - 4.5).abs() < 1e-6, "one run can't spend more than what's left");
}

#[test]
fn a_change_midway_says_what_it_undoes_and_waits_for_a_yes() {
    let mut t = team("change");
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.plan(id);
    t.app.approve_project(id).unwrap();
    t.app.tick_projects();
    t.builds(id, 1, &[("work/index.html", "one")]);
    t.tests_ok(id, 1);
    t.builds(id, 2, &[("work/mugs.js", "8")]);
    t.tests_ok(id, 2);
    t.app.project_say(id, "Make it 12 mugs, and add a basket");
    t.app.tick_projects();
    assert_eq!(t.p(id).chief_job.as_ref().unwrap().kind, JobKind::Talk);
    let b = t.h(t.build);
    t.chief_says(id, &format!("{{\"reply\": \"I can.\", \"change\": {{\"why\": \"More mugs\", \"edit\": [{{\"n\": 2, \"text\": \"12 mugs show\"}}], \"add\": [{{\"text\": \"The basket keeps its mugs\", \"test\": \"Add and reload\", \"builder\": \"{b}\", \"after\": [2]}}]}}}}"));
    let c = t.p(id).change.clone().expect("it waits for a yes");
    assert_eq!(t.p(id).loses(&c), vec![2]);
    assert!(t.app.change_cost(t.p(id), &c).0 > 0.0);
    assert_eq!(t.p(id).item(2).unwrap().text, "8 mugs show", "nothing changes before the yes");
    t.app.answer_change(id, true);
    let p = t.p(id);
    assert_eq!(p.item(2).unwrap().text, "12 mugs show");
    assert_eq!(p.items.iter().map(|i| i.full).collect::<Vec<_>>(), [false, false, false, true], "the full run stays last");
    assert_eq!(p.items[2].tester, t.test);
    assert!(std::fs::read_to_string(p.folder.join("plan.md")).unwrap().contains("12 mugs show"));
    // a no leaves everything alone
    let before = p.items.clone();
    t.app.projects.get_mut(id).unwrap().change = Some(Change { remove: vec![1], ..Default::default() });
    t.app.answer_change(id, false);
    assert_eq!(t.p(id).items, before);
}

#[test]
fn only_what_needs_the_person_waits_and_the_rest_carries_on() {
    let mut t = team("needs");
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.chief_says(id, "{}");
    let (b, te) = (t.h(t.build), t.h(t.test));
    t.chief_says(id, &format!("{{\"items\": [{{\"text\": \"A card payment goes through\", \"builder\": \"{b}\", \"tester\": \"{te}\"}}, {{\"text\": \"The page opens\", \"builder\": \"{b}\", \"tester\": \"{te}\"}}], \"team\": [{{\"agent\": \"{b}\", \"builds\": true}}, {{\"agent\": \"{te}\", \"tests\": true}}], \"yours\": [{{\"title\": \"Open a payment account\", \"why\": \"It has to be in your name.\", \"steps\": [\"Sign up\", \"Copy the test key\"], \"minutes\": 10, \"holds_up\": [1]}}]}}"));
    t.app.approve_project(id).unwrap();
    t.app.tick_projects();
    assert_eq!(t.shown(id, 1), Shown::NeedsYou);
    assert_eq!(t.p(id).work_job.as_ref().unwrap().kind, JobKind::Build(2), "the rest goes on");
    let needs = std::fs::read_to_string(t.p(id).folder.join("needs-you.md")).unwrap();
    assert!(needs.contains("Open a payment account") && needs.contains("2. Copy the test key"));
    // the key they paste goes in a file, not in any message
    let key = "sk_test_51MzQ2vKq8Zb7YtR4nWcXe9pLs0UaGhJkDfV3iOo";
    let a = t.open(id)[0].id;
    t.app.answer_ask(id, a, Reply::Done, key).unwrap();
    let p = t.p(id);
    assert!(std::fs::read_to_string(p.folder.join(crate::project_files::KEYS)).unwrap().contains(key));
    assert!(!serde_json::to_string(p).unwrap().contains(key), "the key isn't in what Rookery saves");
    assert_eq!(t.shown(id, 1), Shown::NotStarted);
}

#[test]
fn an_action_that_needs_a_yes_is_asked_in_the_project_and_runs_once() {
    let mut t = team("allow");
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.plan(id);
    t.app.approve_project(id).unwrap();
    t.app.tick_projects();
    let j = t.p(id).work_job.clone().unwrap();
    assert_eq!(t.app.projects.run_for(j.qid).unwrap().permission, Permission::Workspace, "files in the folder, no commands");
    t.app.projects.asked(j.qid, "Run a command".into(), "npm install".into(), "Bash(npm install)".into());
    t.end(&j, "{\"done\": false}", None);
    let a = t.open(id);
    assert!(matches!(&a[0].kind, AskKind::Allow { detail, .. } if detail == "npm install"));
    assert!(t.p(id).work_job.is_none());
    t.app.answer_ask(id, a[0].id, Reply::AllowOnce, "").unwrap();
    t.app.tick_projects();
    let j = t.p(id).work_job.clone().unwrap();
    let r = t.app.projects.run_for(j.qid).unwrap();
    assert_eq!((r.grants, r.permission), (vec!["Bash(npm install)".to_string()], Permission::Workspace));
    t.builds(id, 1, &[("work/index.html", "1")]);
    let j = t.p(id).work_job.clone().unwrap();
    assert!(t.app.projects.run_for(j.qid).unwrap().grants.is_empty(), "once means once");
    t.app.projects.asked(j.qid, "Run a command".into(), "npm test".into(), "Bash(npm test)".into());
    t.end(&j, "{\"result\": \"needs_person\"}", None);
    let a = t.open(id);
    t.app.answer_ask(id, a[0].id, Reply::AllowAll, "").unwrap();
    t.app.tick_projects();
    let j = t.p(id).work_job.clone();
    if let Some(j) = j {
        assert_eq!(t.app.projects.run_for(j.qid).unwrap().permission, if t.p(id).commands { Permission::Full } else { Permission::Workspace });
    }
}

#[test]
fn the_chief_can_only_read_and_messages_stay_inside() {
    let mut t = team("reads");
    let id = start(&mut t, CheckIn::OnlyStuck);
    let j = t.p(id).chief_job.clone().unwrap();
    let r = t.app.projects.run_for(j.qid).unwrap();
    assert!(r.reads_only && r.permission == Permission::Ask);
    assert_eq!(t.app.quiet_room(j.qid), Some(id), "its words stay out of its own chat");
    let e = t.app.handle_tool(t.chief, "message_agent", &serde_json::json!({"to": "x", "message": "hi"}));
    assert!(e.unwrap_err().contains("Rookery hands the work on"));
    t.app.handle_tool(t.chief, "remember", &serde_json::json!({"fact": "Prices are in SEK"})).unwrap();
    assert_eq!(t.p(id).learned, ["Prices are in SEK"]);
    assert!(t.app.agent_by_id(t.chief).unwrap().memories.iter().all(|m| !m.text.contains("SEK")));
}

#[test]
fn a_restart_in_the_middle_of_a_step_loses_nothing() {
    let mut t = team("restart");
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.plan(id);
    t.app.approve_project(id).unwrap();
    t.app.tick_projects();
    let j = t.p(id).work_job.clone().unwrap();
    let json = crate::persist::snapshot_json(&t.app);
    let mut b = App::demo();
    crate::persist::apply_json(&mut b, &json);
    let p = b.projects.get(id).unwrap();
    assert_eq!(p.work_job.as_ref().unwrap().qid, j.qid);
    assert!(b.flow_jobs.contains_key(&j.qid), "its answer is still owed");
    assert!(p.latest().unwrap().text.contains("closed in the middle"));
    // an old save, from before projects, opens with none
    let mut v: serde_json::Value = serde_json::from_str(&json).unwrap();
    v.as_object_mut().unwrap().remove("projects");
    let mut c = App::demo();
    crate::persist::apply_json(&mut c, &v.to_string());
    assert!(c.projects.list.is_empty());
    assert!(!c.agents.is_empty());
}

#[test]
fn limits_errors_and_a_missing_builder_each_say_what_to_do() {
    let mut t = team("errors");
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.plan(id);
    t.app.approve_project(id).unwrap();
    t.app.tick_projects();
    let j = t.p(id).work_job.clone().unwrap();
    t.end(&j, "", Some("Claude Code hit a usage or rate limit. Wait a bit and send again. (429)"));
    let p = t.p(id);
    assert_eq!(p.state, State::Running);
    assert!(p.not_before > crate::mail::now_secs() && p.work_job.is_none());
    assert_eq!(p.item(1).unwrap().st, St::Todo);
    t.app.projects.get_mut(id).unwrap().not_before = 0;
    t.app.tick_projects();
    let j = t.p(id).work_job.clone().unwrap();
    t.end(&j, "", Some("Claude Code is signed out. Open Settings"));
    assert!(matches!(t.p(id).pause, Some(Pause::Engine { .. })));
    t.app.resume_project(id);
    t.app.agents[1].archived = true;
    t.app.tick_projects();
    assert!(matches!(t.p(id).pause, Some(Pause::Team { .. })), "{:?}", t.p(id).pause);
}

#[test]
fn a_finished_project_opens_again_with_the_same_team() {
    let mut t = team("again");
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.plan(id);
    t.app.approve_project(id).unwrap();
    t.app.tick_projects();
    t.builds(id, 1, &[("work/index.html", "one")]);
    t.tests_ok(id, 1);
    t.app.wrap_up_project(id);
    t.chief_says(id, "sorry, no JSON");
    let p = t.p(id);
    assert_eq!(p.state, State::Finished);
    let r = p.report.clone().unwrap();
    assert!(r.have.contains("The page opens") && r.untested[0].contains("8 mugs show"), "{r:?}");
    t.app.project_say(id, "Now add a basket");
    t.app.tick_projects();
    t.chief_says(id, "{\"reply\": \"Yes.\", \"change\": {\"why\": \"A basket\", \"add\": [{\"text\": \"The basket works\"}]}}");
    t.app.answer_change(id, true);
    t.app.tick_projects();
    assert_eq!(t.p(id).state, State::Running);
    let j = t.p(id).work_job.clone().unwrap();
    assert_eq!(j.agent, t.build);
}

#[test]
fn added_files_are_copied_and_the_originals_are_never_touched() {
    let mut t = team("files");
    let mine = t.dir.join("mine");
    std::fs::create_dir_all(mine.join("photos")).unwrap();
    std::fs::write(mine.join("photos/a.png"), "a").unwrap();
    std::fs::write(mine.join("photos/.env"), "KEY=1").unwrap();
    std::fs::write(mine.join("prices.csv"), "mug,99").unwrap();
    std::fs::write(mine.join("id_rsa"), "secret").unwrap();
    use crate::project_files::{link, look_at};
    assert_eq!(look_at(&mine.join("id_rsa"), false).unwrap_err(), "secret:id_rsa");
    assert!(link("not a link").is_err() && link("a@b.com").is_err());
    let inputs = vec![look_at(&mine.join("photos"), false).unwrap(), look_at(&mine.join("prices.csv"), false).unwrap(), link("example.com/style").unwrap()];
    assert_eq!(inputs[2].from, "https://example.com/style");
    let s = Start { name: "Files".into(), goal: "g".into(), chief: t.chief, mode: Mode::Chief, picked: vec![], check: CheckIn::Milestones, max_usd: 5.0, folder: None, inputs };
    let id = t.app.start_project(s).unwrap();
    let f = t.p(id).folder.clone();
    assert!(f.join("from-you/photos/a.png").exists() && f.join("from-you/prices.csv").exists());
    assert!(!f.join("from-you/photos/.env").exists(), "keys stay behind");
    assert!(t.p(id).talk[0].text.contains(".env"));
    t.app.projects.get_mut(id).unwrap().take_out(1);
    assert!(!f.join("from-you/prices.csv").exists());
    assert!(mine.join("prices.csv").exists(), "only the copy goes");
    // "May change": the team works in the folder itself, after a copy is kept
    t.app.projects.get_mut(id).unwrap().state = State::Running;
    t.app.project_folder_mode(id, 0).unwrap();
    let i = &t.p(id).inputs[0];
    assert!(i.may_change && std::path::Path::new(&i.before).join("a.png").exists());
}

#[test]
fn work_in_the_persons_own_folder_keeps_a_copy_and_its_papers_apart() {
    let mut t = team("own");
    let own = t.dir.join("site");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("index.html"), "old").unwrap();
    let s = Start { name: "Site".into(), goal: "g".into(), chief: t.chief, mode: Mode::Chief, picked: vec![], check: CheckIn::OnlyStuck, max_usd: 25.0, folder: Some(own.clone()), inputs: vec![] };
    let id = t.app.start_project(s.clone()).unwrap();
    assert!(t.app.start_project(s).is_err(), "two projects never share a folder");
    t.plan(id);
    t.app.approve_project(id).unwrap();
    assert!(own.join("rookery-project/plan.md").exists());
    assert_eq!(std::fs::read_to_string(std::path::Path::new(&t.p(id).before).join("index.html")).unwrap(), "old");
    assert!(crate::project_files::folder_problem(&PathBuf::from("/")).is_some());
}

#[test]
fn codex_and_claude_record_each_call_with_its_own_result() {
    use crate::engines::{EngineEvent as E, LineParser};
    let mut c = crate::engines::claude::Parser::new().recording(true);
    let mut ev = Vec::new();
    for l in [
        r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"npm test"}},{"type":"tool_use","id":"t2","name":"Read","input":{"file_path":"/a/b"}}]}}"#,
        r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t2","content":"file"},{"type":"tool_result","tool_use_id":"t1","is_error":true,"content":"1 failed"}]}}"#,
    ] {
        ev.extend(c.parse(l));
    }
    assert!(ev.contains(&E::Did { id: "t1".into(), what: "Bash".into(), detail: "npm test".into() }));
    assert!(ev.contains(&E::Got { id: "t1".into(), failed: true, text: "1 failed".into() }));
    let mut x = crate::engines::codex::Parser::new().recording(true);
    let ev = x.parse(r#"{"type":"item.completed","item":{"id":"i1","type":"command_execution","command":"bash -lc 'npm test'","aggregated_output":"12 passed","exit_code":0,"status":"completed"}}"#);
    assert!(ev.contains(&E::Did { id: "i1".into(), what: "Ran".into(), detail: "bash -lc 'npm test'".into() }));
    assert!(ev.contains(&E::Got { id: "i1".into(), failed: false, text: "12 passed".into() }));
    // and nothing extra in an ordinary run
    let mut c = crate::engines::claude::Parser::new();
    assert!(!c.parse(r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}]}}"#).iter().any(|e| matches!(e, E::Did { .. })));
}

#[test]
fn a_real_run_works_in_the_projects_folder_and_leaves_the_agents_chat_alone() {
    use crate::model::engine_run::engine_tests::{claude_agent_for, fake_claude_for};
    let mut t = team("run");
    let home = fake_claude_for("projrun");
    let k = claude_agent_for(&mut t.app, &home);
    let chief = t.app.agents[k].id;
    t.app.agents[k].session = SessionState::Ready;
    t.chief = chief;
    let id = start(&mut t, CheckIn::Milestones);
    let begin = std::time::Instant::now();
    while (t.app.engines_busy() || t.p(id).chief_job.as_ref().is_some_and(|j| j.kind == JobKind::Questions)) && begin.elapsed().as_secs() < 10 {
        t.app.tick_time(0.5);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let f = t.p(id).folder.clone();
    let args = std::fs::read_to_string(f.join("args.txt")).expect("it ran in the project's folder");
    assert!(args.contains("--permission-mode\ndefault"), "the chief can only read: {args}");
    assert!(std::fs::read_to_string(f.join("prompt.txt")).unwrap().contains("A small shop for my mugs"));
    let a = t.app.agent_by_id(chief).unwrap();
    assert!(a.messages.iter().all(|m| m.kind == MsgKind::Approval), "{:?}", a.messages.iter().map(|m| m.text.clone()).collect::<Vec<_>>());
    assert!(a.room_sessions.contains_key(&id) && a.engine_session.is_none());
}

#[test]
fn a_changed_line_drops_its_old_question_and_an_old_yes_cannot_prove_it() {
    let mut t = team("oldask");
    let id = start(&mut t, CheckIn::OnlyStuck);
    let p = t.app.projects.get_mut(id).unwrap();
    p.items = vec![Item { n: 1, text: "It looks calm".into(), judge: true, st: St::Built, ..Default::default() }];
    let ask = |id: u64, kind: AskKind| Ask { id, kind, title: "?".into(), why: String::new(), steps: Vec::new(), minutes: 0, items: vec![1], hold: false, at: 0, agent: 0, answer: None, beside: false, wish: Wish::Do };
    p.asks = vec![ask(901, AskKind::Judge), ask(902, AskKind::Do)];
    p.apply(&Change { edit: vec![(1, "It looks loud".into(), String::new())], ..Default::default() });
    // what only the person can do is still theirs to do
    assert_eq!(p.open_asks().map(|a| a.id).collect::<Vec<_>>(), [902]);
    t.app.answer_ask(id, 901, Reply::Yes, "").unwrap();
    assert_eq!(t.p(id).item(1).unwrap().st, St::Fix, "the old yes was for the old words");
}

#[test]
fn a_new_job_for_the_chief_stops_the_one_before_it() {
    let mut t = team("onejob");
    let id = start(&mut t, CheckIn::OnlyStuck);
    let old = t.p(id).chief_job.clone().unwrap();
    t.app.wrap_up_project(id);
    let new = t.p(id).chief_job.clone().unwrap();
    assert_eq!(new.kind, JobKind::Report);
    assert!(!t.app.job_alive(old.agent, old.qid), "the old one would run on unseen");
    assert!(t.app.job_alive(new.agent, new.qid));
}

#[test]
fn a_key_a_command_prints_is_never_kept_and_a_retry_keeps_the_remark() {
    let mut t = team("keys");
    let id = start(&mut t, CheckIn::OnlyStuck);
    let key = format!("sk-ant-api03-{}", "aB3dE5fG7h".repeat(4));
    let q = t.p(id).chief_job.clone().unwrap().qid;
    t.app.projects.did(q, "a".into(), "Bash".into(), "env".into());
    t.app.projects.got(q, "a", false, format!("KEY={key}\nready"));
    let out = t.p(id).chief_job.clone().unwrap().steps[0].out.clone();
    assert!(!out.contains(&key) && out.contains("ready"), "{out}");

    let p = t.app.projects.get_mut(id).unwrap();
    p.state = State::Plan;
    p.items = vec![Item { n: 1, text: "A page".into(), ..Default::default() }];
    t.app.replan(id, &format!("Make it blue, with {key}"));
    assert!(!t.p(id).talk.iter().any(|l| l.text.contains(&key)));
    t.app.project_retry(id);
    let j = t.p(id).chief_job.clone().unwrap();
    let prompt = t.app.agent_by_id(j.agent).unwrap().queue.iter().find(|q| q.id == j.qid).unwrap().text.clone();
    assert!(prompt.contains("Make it blue") || t.app.agent_by_id(j.agent).unwrap().prompts.get(&j.qid).is_some_and(|p| p.contains("Make it blue")));
}

const FILM: &str = "{\"skill\": \"edit video\", \"why\": \"The page needs films\", \"items\": [2, 99], \"name\": \"Fennel\", \"job\": \"Cuts short product films\", \"instructions\": \"Keep films under 20 seconds.\", \"builds\": true}";

/// A plan whose second line needs a skill nobody has.
fn plan_missing(t: &mut Team, id: u64) {
    let (b, te) = (t.h(t.build), t.h(t.test));
    t.chief_says(id, &format!("{{\"items\": [{{\"text\": \"The page opens\", \"builder\": \"{b}\", \"tester\": \"{te}\"}}, {{\"text\": \"Each mug has a film\", \"builder\": \"{b}\", \"tester\": \"{te}\"}}], \"team\": [{{\"agent\": \"{b}\", \"job\": \"Builds\", \"builds\": true}}, {{\"agent\": \"{te}\", \"job\": \"Tests\", \"tests\": true}}], \"missing\": [{FILM}]}}"));
    assert_eq!(t.p(id).state, State::Plan, "{:?}", t.p(id).trouble);
}

#[test]
fn a_missing_skill_is_named_in_the_plan_and_only_a_yes_makes_the_agent() {
    let mut t = team("hire");
    let id = start(&mut t, CheckIn::OnlyStuck);
    let j = t.p(id).chief_job.clone().unwrap();
    t.end(&j, "{\"questions\": []}", None);
    let j = t.p(id).chief_job.clone().unwrap();
    let asked = t.app.agent_by_id(t.chief).unwrap().prompts[&j.qid].clone();
    assert!(asked.contains("\"missing\": [{\"skill\""), "the chief is asked who is missing: {asked}");
    let before = t.app.agents.len();
    plan_missing(&mut t, id);
    let h = t.p(id).hires[0].clone();
    assert_eq!((h.skill.as_str(), h.items.as_slice()), ("edit video", &[2][..]), "only lines that exist");
    assert_eq!(t.app.agents.len(), before, "a draft isn't an agent");
    assert!(t.app.approve_project(id).unwrap_err().contains("edit video"), "it can't be overlooked");
    // something being written on Home is left alone
    crate::creator::open_draft(&mut t.app);
    t.app.draft.name = "Half written".into();
    let (tab, sel) = (t.app.tab, t.app.selected);
    t.app.answer_hire(id, h.id, Fill::Create { name: h.name.clone(), job: h.job.clone(), told: h.told.clone() }).unwrap();
    assert!(t.app.draft.open && t.app.draft.name == "Half written" && t.app.tab == tab && t.app.selected == sel);
    assert_eq!(t.app.agents.len(), before + 1);
    let a = t.app.agents.last().unwrap();
    assert_eq!((a.name.as_str(), a.permission), ("Fennel", Permission::Ask));
    assert!(a.instructions.contains("ask before deleting anything") && a.instructions.contains("under 20 seconds"), "{}", a.instructions);
    let (new, p) = (a.id, t.p(id));
    assert!(p.hires.is_empty() && p.member(new).is_some_and(|m| m.mine));
    assert_eq!((p.item(1).unwrap().builder, p.item(2).unwrap().builder, p.item(2).unwrap().tester), (t.build, new, t.test));
    assert!(std::fs::read_to_string(p.folder.join("plan.md")).unwrap().contains("Fennel is new"));
    // pressed twice: still one agent
    t.app.answer_hire(id, h.id, Fill::Create { name: "Fennel".into(), job: "x".into(), told: String::new() }).unwrap();
    assert_eq!(t.app.agents.len(), before + 1);
    // the same name again gets a name and a handle of its own
    crate::creator::make_hire(&mut t.app, "Fennel", "Cuts films", "");
    let a = t.app.agents.last().unwrap();
    assert!(a.name == "Fennel 2" && t.app.agents.iter().filter(|x| x.handle == a.handle).count() == 1);
    // nobody has seen the new one's engine answer yet
    assert!(t.app.approve_project(id).unwrap_err().contains("still trying"));
    t.answers(id);
    t.app.approve_project(id).unwrap();
}

#[test]
fn a_missing_skill_can_go_to_someone_there_or_be_done_without() {
    let mut t = team("cover");
    let other = t.app.agents[3].id;
    t.app.agents[3].provider = Provider::Claude;
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.chief_says(id, "{\"questions\": []}");
    plan_missing(&mut t, id);
    let (h, n) = (t.p(id).hires[0].id, t.app.agents.len());
    assert!(t.app.answer_hire(id, h, Fill::Use(t.chief)).is_err(), "the chief builds nothing");
    t.app.answer_hire(id, h, Fill::Use(other)).unwrap();
    assert_eq!(t.p(id).item(2).unwrap().builder, other);
    // a new plan names it again; this time they go without
    t.app.replan(id, "Shorter films");
    plan_missing(&mut t, id);
    assert_eq!(t.p(id).hires.len(), 1);
    let h = t.p(id).hires[0].id;
    t.app.answer_hire(id, h, Fill::Without).unwrap();
    assert_eq!(t.app.agents.len(), n);
    assert!(t.p(id).known().contains("without someone who can edit video"), "the next plan knows");
    // a full house makes nobody
    t.app.replan(id, "Again");
    plan_missing(&mut t, id);
    let h = t.p(id).hires[0].id;
    let p = t.app.projects.get_mut(id).unwrap();
    while p.team.len() + 1 < TEAM_MAX {
        let agent = 5000 + p.team.len() as u64;
        p.team.push(Member { agent, job: "x".into(), builds: false, tests: false, mine: false });
    }
    assert!(t.app.answer_hire(id, h, Fill::Create { name: "A".into(), job: "b".into(), told: String::new() }).is_err());
    assert_eq!((t.app.agents.len(), t.p(id).hires.len()), (n, 1));
    // the line is taken off: nobody is missing any more
    t.app.projects.get_mut(id).unwrap().no_longer_needs(2);
    assert!(t.p(id).hires.is_empty());
}

#[test]
fn a_skill_missed_halfway_holds_only_its_line_and_isnt_asked_for_twice() {
    let mut t = team("midway");
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.chief_says(id, "{\"questions\": []}");
    let (b, te) = (t.h(t.build), t.h(t.test));
    t.chief_says(id, &format!("{{\"items\": [{{\"text\": \"Each mug has a film\", \"builder\": \"{b}\", \"tester\": \"{te}\"}}, {{\"text\": \"The page opens\", \"builder\": \"{b}\", \"tester\": \"{te}\"}}], \"team\": [{{\"agent\": \"{b}\", \"job\": \"Builds\", \"builds\": true}}, {{\"agent\": \"{te}\", \"job\": \"Tests\", \"tests\": true}}]}}"));
    t.app.approve_project(id).unwrap();
    t.app.tick_projects();
    let j = t.p(id).work_job.clone().unwrap();
    assert!(t.app.agent_by_id(j.agent).unwrap().prompts[&j.qid].contains("\"missing\": [{\"skill\""));
    let says = format!("{{\"done\": false, \"made\": \"\", \"missing\": [{FILM}]}}");
    t.end(&j, &says, None);
    assert_eq!(t.p(id).hires[0].items, [1], "the line it was on, whatever it wrote");
    assert_eq!((t.p(id).item(1).unwrap().tries, t.p(id).needs()), (0, 1), "not a failed try");
    assert_eq!(t.shown(id, 1), Shown::NeedsYou);
    assert!(std::fs::read_to_string(t.p(id).folder.join("needs-you.md")).unwrap().contains("edit video"));
    // the rest carries on, also after a restart
    let kept: Project = serde_json::from_str(&serde_json::to_string(t.p(id)).unwrap()).unwrap();
    assert_eq!(kept.hires, t.p(id).hires);
    t.builds(id, 2, &[("work/index.html", "x")]);
    t.tests_ok(id, 2);
    assert!(t.p(id).work_job.is_none(), "now it waits");
    let h = t.p(id).hires[0].id;
    t.app.answer_hire(id, h, Fill::Without).unwrap();
    t.app.tick_projects();
    let j = t.p(id).work_job.clone().unwrap();
    assert_eq!(j.kind, JobKind::Build(1));
    let told = &t.app.agent_by_id(j.agent).unwrap().prompts[&j.qid];
    assert!(!told.contains("\"missing\"") && told.contains("without someone who can edit video"));
    t.end(&j, &says, None);
    assert!(t.p(id).hires.is_empty(), "they already said no");
    assert_eq!(t.p(id).item(1).unwrap().tries, 1);
}

#[test]
fn a_change_of_plan_brings_its_missing_skill_along_after_the_yes() {
    let mut t = team("changehire");
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.plan(id);
    t.app.approve_project(id).unwrap();
    t.app.tick_projects();
    let says = "{\"reply\": \"I can.\", \"change\": {\"why\": \"Films\", \"add\": [{\"text\": \"Each mug has a film\"}]}, \"missing\": [{\"skill\": \"edit video\", \"new\": [1], \"name\": \"Fennel\", \"job\": \"Cuts films\", \"builds\": true}]}";
    for yes in [false, true] {
        t.app.project_say(id, "Add a film of each mug");
        t.app.tick_projects();
        t.chief_says(id, says);
        assert!(t.p(id).hires.is_empty() && t.p(id).change.as_ref().unwrap().hires.len() == 1, "it waits for the yes");
        t.app.answer_change(id, yes);
        assert_eq!(t.p(id).hires.len(), yes as usize);
    }
    let p = t.p(id);
    let new = p.items.iter().find(|x| x.text == "Each mug has a film").unwrap().n;
    assert_eq!(p.hires[0].items, [new]);
    assert_eq!(t.shown(id, new), Shown::NeedsYou);
    let h = p.hires[0].clone();
    t.app.answer_hire(id, h.id, Fill::Create { name: h.name, job: h.job, told: h.told }).unwrap();
    let a = t.app.agents.last().unwrap().id;
    assert_eq!(t.p(id).item(new).unwrap().builder, a);
}

#[test]
fn a_project_saved_before_missing_skills_still_opens() {
    let mut t = team("oldsave");
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.plan(id);
    let mut v = serde_json::to_value(t.p(id)).unwrap();
    v.as_object_mut().unwrap().remove("hires");
    v["items"].as_array_mut().unwrap().iter_mut().for_each(|i| {
        i.as_object_mut().unwrap().remove("without");
    });
    let p: Project = serde_json::from_value(v).unwrap();
    assert!(p.hires.is_empty() && p.items.len() == 3);
}

fn draft(id: u64, name: &str, items: &[u32]) -> Hire {
    Hire { id, skill: format!("do what {name} does"), items: items.to_vec(), name: name.into(), job: "Does it".into(), builds: true, ..Default::default() }
}

/// A planned project with a full team: builders 11 to 14 (12 with nothing to
/// do) and one tester, 15.
fn full_house() -> Project {
    let mut p = Project::blank(1, "Mug shop", "A shop", 10);
    p.state = State::Plan;
    p.team = (11..=15).map(|a| Member { agent: a, job: "x".into(), builds: a != 15, tests: a == 15, mine: false }).collect();
    p.items = [11, 11, 11, 13, 13, 14].iter().enumerate().map(|(k, b)| Item { n: k as u32 + 1, text: "x".into(), builder: *b, tester: 15, ..Default::default() }).collect();
    p.items.push(Item { n: 7, text: "One full run".into(), full: true, builder: 11, tester: 15, ..Default::default() });
    p
}

#[test]
fn the_ones_with_the_least_to_do_step_aside_and_your_own_picks_come_last() {
    let mut p = full_house();
    let h = [draft(1, "A", &[4]), draft(2, "B", &[]), draft(3, "C", &[])];
    let order = |p: &Project, h: &[Hire]| p.leavers(h).iter().map(|l| (l.0.agent, l.2)).collect::<Vec<_>>();
    assert_eq!(order(&p, &h[..1]), [(12, true), (14, true), (13, true), (11, true), (15, false)]);
    assert_eq!(p.who_leaves(&h[..1]), Some(vec![12]));
    // 13 and 14 would each have one line left, and 14 has fewer now
    p.team[1].mine = true;
    assert_eq!(p.who_leaves(&h[..1]), Some(vec![14]), "not your pick, though it has nothing to do");
    let mut out = p.who_leaves(&h).unwrap();
    out.sort_unstable();
    assert_eq!(out, [11, 13, 14], "still not your pick, nor the tester");
    // room enough: nobody has to
    p.team.truncate(2);
    assert_eq!(p.who_leaves(&h[..1]), Some(Vec::new()));
}

#[test]
fn the_last_tester_never_steps_aside_unless_the_new_one_tests() {
    let mut p = full_house();
    p.team.iter_mut().for_each(|m| m.mine = m.agent != 15);
    let mut h = draft(1, "A", &[1]);
    assert!(!p.can_leave(&[h.clone()], &[15]));
    assert_ne!(p.who_leaves(&[h.clone()]), Some(vec![15]), "even when all the others are your picks");
    // five drafts would leave nobody who tests
    let five: Vec<Hire> = (0..5).map(|k| draft(k, "A", &[])).collect();
    assert_eq!(p.who_leaves(&five), None);
    // a new tester can take over
    (h.builds, h.tests) = (false, true);
    h.items = vec![1, 2, 3, 4, 5, 6, 7];
    assert!(p.can_leave(&[h], &[15]));
    // a tester who built the only line the other one would have to test
    let mut p = full_house();
    p.team[0].tests = true;
    p.items[0].by = vec![11];
    p.items[0].st = St::Proven;
    assert!(!p.can_leave(&[draft(1, "A", &[])], &[15]), "a proven line may need another test");
    // nor does anyone leave in the middle of a step, nor the chief
    let mut p = full_house();
    p.work_job = Some(Job { qid: 1, agent: 12, kind: JobKind::Build(1), at: 0, steps: Vec::new(), refused: Vec::new(), runs: Vec::new(), grants: Vec::new(), heard: 0 });
    assert!(!p.can_leave(&[], &[12]) && !p.can_leave(&[], &[10]) && p.can_leave(&[], &[13]));
}

#[test]
fn a_swap_happens_whole_or_not_at_all() {
    let mut t = team("swap");
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.chief_says(id, "{\"questions\": []}");
    plan_missing(&mut t, id);
    let (n, h) = (t.app.agents.len(), t.p(id).hires[0].clone());
    let make = vec![(h.id, h.name.clone(), h.job.clone(), h.told.clone())];
    let p = t.app.projects.get_mut(id).unwrap();
    while p.team.len() + 1 < TEAM_MAX {
        p.team.push(Member { agent: 5000 + p.team.len() as u64, job: "x".into(), builds: true, tests: false, mine: false });
    }
    let was = t.p(id).team.clone();
    assert!(t.app.create_hires(id, &make, &[]).is_err(), "full");
    assert!(t.app.create_hires(id, &make, &[t.test]).is_err(), "the last tester");
    assert!(t.app.create_hires(id, &[(h.id, " ".into(), "x".into(), String::new())], &[5002]).is_err(), "no name");
    assert_eq!((t.app.agents.len(), &t.p(id).team, t.p(id).hires.len()), (n, &was, 1), "nothing changed");
    // a plan that was saved and opened again takes the swap all the same
    let kept: Project = serde_json::from_str(&serde_json::to_string(t.p(id)).unwrap()).unwrap();
    assert_eq!(kept.who_leaves(&kept.hires), Some(vec![5002]));
    *t.app.projects.get_mut(id).unwrap() = kept;
    t.app.create_hires(id, &make, &[5002]).unwrap();
    let new = t.app.agents.last().unwrap().id;
    let p = t.p(id);
    assert!(p.member(new).is_some() && p.member(5002).is_none() && p.team.len() + 1 == TEAM_MAX);
    assert_eq!((p.item(2).unwrap().builder, p.item(2).unwrap().tester), (new, t.test));
    // pressed twice: still one agent, and nobody else leaves
    t.app.create_hires(id, &make, &[5003]).unwrap();
    assert!(t.app.agents.len() == n + 1 && t.p(id).member(5003).is_some());
}

#[test]
fn a_plan_keeps_only_who_has_a_line_and_your_picks_and_knows_the_size() {
    let mut t = team("idle");
    let spare = t.app.agents[3].id;
    t.app.agents[3].provider = Provider::Claude;
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.chief_says(id, "{\"questions\": []}");
    let j = t.p(id).chief_job.clone().unwrap();
    let asked = t.app.agent_by_id(t.chief).unwrap().prompts[&j.qid].clone();
    assert!(asked.contains("At most 5 of them, because a team is 6 with you") && asked.contains("together are at most 5"), "{asked}");
    let (b, te, s) = (t.h(t.build), t.h(t.test), t.h(spare));
    let film2 = FILM.replace("edit video", "record sound");
    let plan = format!("{{\"items\": [{{\"text\": \"The page opens\", \"builder\": \"{b}\", \"tester\": \"{te}\"}}, {{\"text\": \"Each mug has a film\", \"builder\": \"{b}\", \"tester\": \"{te}\"}}], \"team\": [{{\"agent\": \"{b}\", \"job\": \"Builds\", \"builds\": true}}, {{\"agent\": \"{te}\", \"job\": \"Tests\", \"tests\": true}}, {{\"agent\": \"{s}\", \"job\": \"Helps\", \"builds\": true}}], \"missing\": [{FILM}, {film2}]}}");
    t.chief_says(id, &plan);
    assert!(t.p(id).member(spare).is_none(), "it had nothing to do");
    assert!(t.p(id).member(t.build).is_some() && t.p(id).member(t.test).is_some());
    // the same agent drafted twice is one agent with both skills
    assert_eq!(t.p(id).hires.len(), 1);
    assert_eq!(t.p(id).hires[0].skill, "edit video and record sound");
    // someone the person wanted stays, also without a line
    t.app.projects.get_mut(id).unwrap().team.push(Member { agent: spare, job: "Helps".into(), builds: true, tests: false, mine: true });
    t.app.replan(id, "Again");
    t.chief_says(id, &plan);
    assert!(t.p(id).member(spare).is_some_and(|m| m.mine));
}

#[test]
fn a_full_team_swaps_halfway_and_a_line_tested_by_someone_who_left_is_tested_again() {
    let mut t = team("swapmid");
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.plan(id);
    t.app.approve_project(id).unwrap();
    t.app.tick_projects();
    t.builds(id, 1, &[("work/index.html", "x")]);
    t.tests_ok(id, 1);
    t.app.project_say(id, "Add a film of each mug");
    t.app.pause_project(id);
    if let Some(j) = t.p(id).work_job.clone() {
        t.app.stop_step_now(id);
        assert!(t.p(id).work_job.is_none(), "{j:?}");
    }
    t.app.tick_projects();
    let j = t.p(id).chief_job.clone().unwrap();
    let asked = t.app.agent_by_id(t.chief).unwrap().prompts[&j.qid].clone();
    assert!(asked.contains("A team is 6 at most") && asked.contains("There are 3 free places now"), "{asked}");
    t.chief_says(id, "{\"reply\": \"I can.\", \"change\": {\"why\": \"Films\", \"add\": [{\"text\": \"Each mug has a film\"}]}, \"missing\": [{\"skill\": \"edit video\", \"new\": [1], \"name\": \"Fennel\", \"job\": \"Cuts films\", \"builds\": true}]}");
    t.app.answer_change(id, true);
    // a second tester and two more, so it's full and the first tester can go
    let second = t.app.agents[3].id;
    t.app.agents[3].provider = Provider::Claude;
    let p = t.app.projects.get_mut(id).unwrap();
    p.team.push(Member { agent: second, job: "Tests too".into(), builds: false, tests: true, mine: true });
    p.team.push(Member { agent: t.chief + 9000, job: "x".into(), builds: true, tests: false, mine: true });
    p.team.push(Member { agent: t.chief + 9001, job: "x".into(), builds: true, tests: false, mine: true });
    let h = t.p(id).hires[0].clone();
    t.app.create_hires(id, &[(h.id, h.name, h.job, h.told)], &[t.test]).unwrap();
    assert!(t.p(id).talk.iter().any(|l| l.text.contains("stepped aside for Fennel")));
    assert_eq!(t.p(id).item(1).unwrap().tester, t.test, "what's proven keeps its record");
    // everything else done: the proven line is tested again, by someone there
    t.app.projects.get_mut(id).unwrap().items.iter_mut().filter(|x| x.n != 1).for_each(|x| x.st = St::LeftOut);
    t.app.test_again(id, Some(1));
    t.app.resume_project(id);
    t.app.tick_projects();
    let j = t.p(id).work_job.clone().expect("a test starts");
    assert_eq!((j.kind, j.agent), (JobKind::Test(1), second));
}

// ------------------------------------------------------ going round in circles

/// The project runs and line 1 has been built once.
fn one_built(tag: &str) -> (Team, u64) {
    let mut t = team(tag);
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.plan(id);
    t.app.approve_project(id).unwrap();
    t.app.tick_projects();
    t.builds(id, 1, &[("work/index.html", "one")]);
    (t, id)
}

const WANTS: &str = "\"needs_person\": [{\"title\": \"Look at the live shop\", \"why\": \"I can't sign in.\", \"steps\": [\"Open it\"], \"minutes\": 5}]";

#[test]
fn a_failed_test_goes_back_to_the_builder_even_when_the_tester_also_asks_for_something() {
    let (mut t, id) = one_built("fail-ask");
    let j = t.p(id).work_job.clone().unwrap();
    t.end(&j, &format!("{{\"result\": \"not_working\", \"problems\": [\"The page is blank\"], {WANTS}}}"), None);
    // the ask is kept, and the builder hears what's wrong without waiting for it
    assert_eq!(t.open(id).len(), 1);
    let j = t.p(id).work_job.clone().expect("the work goes on");
    assert_eq!(j.kind, JobKind::Build(1));
    assert!(t.app.agent_by_id(j.agent).unwrap().prompts[&j.qid].contains("The page is blank"));
    assert_eq!(t.p(id).item(1).unwrap().tries, 1, "it counts as a failure");
    // pressing Done on it doesn't change whose turn it is
    let a = t.open(id)[0].id;
    t.app.answer_ask(id, a, Reply::Done, "").unwrap();
    t.app.tick_projects();
    assert_eq!(t.p(id).work_job.as_ref().unwrap().kind, JobKind::Build(1));
    // once the line is proven, nothing is left asking
    t.builds(id, 1, &[("work/index.html", "two")]);
    t.tests_ok(id, 1);
    assert!(t.open(id).iter().all(|a| a.kind != AskKind::Do));
}

#[test]
fn a_finished_build_is_tested_even_when_the_builder_also_asks_for_something() {
    let mut t = team("built-ask");
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.plan(id);
    t.app.approve_project(id).unwrap();
    t.app.tick_projects();
    let j = t.p(id).work_job.clone().unwrap();
    t.writes(id, &[("work/index.html", "one")]);
    t.end(&j, &format!("{{\"done\": true, \"made\": \"the page\", {WANTS}}}"), None);
    assert_eq!(t.open(id).len(), 1, "the ask is there");
    assert_eq!(t.p(id).work_job.as_ref().expect("the work goes on").kind, JobKind::Test(1));
    // a test that needs the person does wait for them, and is then run again
    let j = t.p(id).work_job.clone().unwrap();
    t.end(&j, &format!("{{\"result\": \"needs_person\", {WANTS}}}"), None);
    assert_eq!(t.shown(id, 1), Shown::NeedsYou);
    let a = t.open(id)[0].id;
    t.app.answer_ask(id, a, Reply::Done, "").unwrap();
    t.app.tick_projects();
    assert_eq!(t.p(id).work_job.as_ref().unwrap().kind, JobKind::Test(1));
}

#[test]
fn a_test_that_keeps_needing_the_person_stops_asking_and_says_its_stuck() {
    let (mut t, id) = one_built("ask-ask");
    for _ in 0..2 {
        let j = t.p(id).work_job.clone().unwrap();
        assert_eq!(j.kind, JobKind::Test(1));
        t.end(&j, &format!("{{\"result\": \"needs_person\", {WANTS}}}"), None);
        let a = t.open(id)[0].clone();
        assert_eq!(a.kind, AskKind::Do);
        t.app.answer_ask(id, a.id, Reply::Done, "").unwrap();
        t.app.tick_projects();
    }
    let j = t.p(id).work_job.clone().unwrap();
    t.end(&j, &format!("{{\"result\": \"needs_person\", {WANTS}}}"), None);
    assert_eq!(t.open(id)[0].kind, AskKind::Stuck, "{:?}", t.open(id));
}

#[test]
fn the_same_test_isnt_run_again_when_the_fix_changed_nothing() {
    let (mut t, id) = one_built("no-change");
    let j = t.p(id).work_job.clone().unwrap();
    t.end(&j, "{\"result\": \"not_working\", \"problems\": [\"The page is blank\"]}", None);
    let j = t.p(id).work_job.clone().unwrap();
    assert_eq!(j.kind, JobKind::Build(1));
    t.end(&j, "{\"done\": true, \"made\": \"nothing new\"}", None);
    let j = t.p(id).work_job.clone().unwrap();
    assert_eq!(j.kind, JobKind::Build(1), "nothing changed, so there's nothing new to test");
    let said = &t.app.agent_by_id(j.agent).unwrap().prompts[&j.qid];
    assert!(said.contains("changed no file") && said.contains("The page is blank"));
    t.end(&j, "{\"done\": true, \"made\": \"nothing new\"}", None);
    assert_eq!(t.open(id)[0].kind, AskKind::Stuck, "three tries come to the person");
}

#[test]
fn a_refused_command_reaches_the_person_even_when_the_step_ended_well() {
    let mut t = team("refused-ok");
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.plan(id);
    t.app.approve_project(id).unwrap();
    t.app.tick_projects();
    let j = t.p(id).work_job.clone().unwrap();
    t.app.projects.asked(j.qid, "Run a command".into(), "ls -la work".into(), "Bash(ls -la work)".into());
    t.app.projects.asked(j.qid, "Run a command".into(), "node work/check.js".into(), "Bash(node work/check.js)".into());
    t.writes(id, &[("work/index.html", "one")]);
    t.end(&j, "{\"done\": true, \"made\": \"the page\"}", None);
    let a = t.open(id);
    assert_eq!(a.len(), 1, "one card: {a:?}");
    assert!(matches!(&a[0].kind, AskKind::Allow { detail, .. } if detail == "node work/check.js"), "the one that matters, not a look round: {a:?}");
    assert_eq!(t.p(id).work_job.as_ref().expect("the work goes on").kind, JobKind::Test(1));
    // a yes while the test runs leaves the test alone
    t.app.answer_ask(id, a[0].id, Reply::AllowAll, "").unwrap();
    assert_eq!(t.p(id).item(1).unwrap().st, St::Testing);
    assert!(t.p(id).commands);
}

#[test]
fn a_failed_test_with_a_refused_command_is_still_a_failed_test() {
    let (mut t, id) = one_built("refused-fail");
    let j = t.p(id).work_job.clone().unwrap();
    t.app.projects.asked(j.qid, "Run a command".into(), "node work/check.js".into(), "Bash(node work/check.js)".into());
    t.end(&j, "{\"result\": \"not_working\", \"problems\": [\"The page is blank\"]}", None);
    assert_eq!(t.p(id).work_job.as_ref().unwrap().kind, JobKind::Build(1));
    assert!(t.open(id).iter().any(|a| matches!(a.kind, AskKind::Allow { .. })));
}

#[test]
fn a_file_the_person_changed_during_a_test_isnt_blamed_on_the_tester() {
    let (mut t, id) = one_built("not-me");
    let j = t.p(id).work_job.clone().unwrap();
    // the tester only looked, in the browser; the file changed meanwhile
    t.app.projects.did(j.qid, "a".into(), "mcp__browser__browser_navigate".into(), "http://localhost".into());
    t.app.projects.got(j.qid, "a", false, "blank".into());
    t.writes(id, &[("work/index.html", "the person's own words")]);
    t.end(&j, "{\"result\": \"not_working\", \"problems\": [\"The page is blank\"]}", None);
    let x = t.p(id).item(1).unwrap();
    assert_eq!((x.tries, x.voids), (1, 0), "{:?}", x.problems);
    assert!(!t.p(id).talk.iter().any(|l| l.text.contains("the tester changed the work")));
}

#[test]
fn a_file_the_person_was_asked_to_delete_isnt_blamed_on_the_tester() {
    let mut t = team("asked-delete");
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.plan(id);
    t.app.approve_project(id).unwrap();
    t.app.tick_projects();
    let j = t.p(id).work_job.clone().unwrap();
    t.writes(id, &[("work/index.html", "one"), ("work/old.js", "x")]);
    t.end(&j, "{\"done\": true, \"made\": \"the page\", \"needs_person\": [{\"title\": \"Delete the old file\", \"why\": \"I can't.\", \"steps\": [\"Delete work/old.js\"]}]}", None);
    let j = t.p(id).work_job.clone().unwrap();
    assert_eq!(j.kind, JobKind::Test(1));
    t.app.projects.did(j.qid, "a".into(), "Bash".into(), "node t.js".into());
    t.app.projects.got(j.qid, "a", false, "blank".into());
    t.writes(id, &[("work/old.js", "")]);
    t.end(&j, "{\"result\": \"not_working\", \"problems\": [\"The page is blank\"]}", None);
    assert_eq!(t.p(id).item(1).unwrap().tries, 1, "{:?}", t.p(id).item(1).unwrap().problems);
}

#[test]
fn whatever_the_mix_a_line_that_goes_round_too_often_stops_and_says_what_it_cost() {
    let (mut t, id) = one_built("rounds");
    // broken off, proving nothing, asking and failing, by turns, with every
    // ask answered: none of them alone reaches its own limit
    let (mut steps, mut tests) = (1, 0);
    let stuck = loop {
        if let Some(a) = t.open(id).into_iter().find(|a| a.kind == AskKind::Stuck) {
            break a;
        }
        assert!(steps < 40, "it never stopped");
        steps += 1;
        // the counters that used to be reset along the way
        if let Some(x) = t.app.projects.get_mut(id).unwrap().item_mut(1) {
            (x.tries, x.errors, x.voids) = (0, 0, 0);
        }
        let Some(j) = t.p(id).work_job.clone() else {
            let a = t.open(id)[0].id;
            t.app.answer_ask(id, a, Reply::Done, "").unwrap();
            t.app.tick_projects();
            continue;
        };
        tests += matches!(j.kind, JobKind::Test(_)) as i32;
        match (&j.kind, tests % 4) {
            (JobKind::Build(1), _) => t.builds(id, 1, &[("work/index.html", &format!("v{steps}"))]),
            (_, 0) => t.end(&j, "", Some("the connection dropped")),
            (_, 1) => t.end(&j, "It works great!", None),
            (_, 2) => t.end(&j, &format!("{{\"result\": \"needs_person\", {WANTS}}}"), None),
            _ => t.end(&j, "{\"result\": \"not_working\", \"problems\": [\"The page is blank\"]}", None),
        }
        t.app.projects.get_mut(id).unwrap().not_before = 0;
        t.app.tick_projects();
    };
    assert!(stuck.why.contains("What was tried") && stuck.why.contains("The page is blank") && stuck.why.contains('$'), "{}", stuck.why);
    assert!(t.p(id).work_job.is_none(), "nothing more is spent");
    // only their own "try again" gives it a new start
    t.app.answer_ask(id, stuck.id, Reply::TryAgain, "").unwrap();
    t.app.tick_projects();
    assert!(t.p(id).work_job.is_some());
}

#[test]
fn a_tick_lost_again_and_again_comes_to_the_person() {
    let (mut t, id) = one_built("lost");
    t.tests_ok(id, 1);
    t.builds(id, 2, &[("work/mugs.js", "8")]);
    t.tests_ok(id, 2);
    let page = t.p(id).folder.join("work/index.html");
    let mut tests = 0;
    while !t.open(id).iter().any(|a| a.kind == AskKind::Stuck) {
        assert!(tests < 20, "it never stopped");
        tests += 1;
        // something keeps writing the file while the full run goes
        std::fs::write(&page, format!("v{tests}")).unwrap();
        t.app.recheck(0, None);
        let j = t.p(id).work_job.clone().unwrap();
        if matches!(j.kind, JobKind::Test(3)) {
            t.end(&j, "{\"result\": \"not_working\", \"problems\": [\"Line 1 isn't proven\"], \"broken\": []}", None);
            // the line itself never fails; keep the full run out of it
            for a in t.open(id).into_iter().filter(|a| a.items != [1]) {
                t.app.answer_ask(id, a.id, Reply::Done, "").unwrap();
            }
            let x = t.app.projects.get_mut(id).unwrap().item_mut(3).unwrap();
            (x.st, x.tries) = (St::Todo, 0);
            if let Some(j) = t.p(id).work_job.clone().filter(|j| j.kind == JobKind::Build(3)) {
                t.app.projects.get_mut(id).unwrap().work_job = None;
                t.app.flow_jobs.remove(&j.qid);
            }
            t.app.tick_projects();
        }
        if t.p(id).work_job.as_ref().is_some_and(|j| j.kind == JobKind::Test(1)) {
            t.tests_ok(id, 1);
        }
    }
    assert!(t.open(id).iter().any(|a| a.kind == AskKind::Stuck && a.items == [1] && a.why.contains("lost its tick")), "{:?}", t.open(id));
}

#[test]
fn what_the_chief_sends_back_is_worked_on_at_once() {
    let (mut t, id) = one_built("chief-fix");
    assert_eq!(t.p(id).work_job.as_ref().unwrap().kind, JobKind::Test(1));
    t.app.project_say(id, "The page is blank on my phone, please have it fixed");
    t.app.tick_projects();
    let said = {
        let j = t.p(id).chief_job.clone().unwrap();
        t.app.agent_by_id(j.agent).unwrap().prompts[&j.qid].clone()
    };
    assert!(said.contains("\"fix\""), "the chief knows how to send work back");
    t.chief_says(id, "{\"reply\": \"It goes back now.\", \"change\": null, \"fix\": [{\"n\": 1, \"what\": \"Blank on a phone\"}]}");
    let j = t.p(id).work_job.clone().expect("work starts");
    assert_eq!(j.kind, JobKind::Build(1));
    assert!(t.app.agent_by_id(j.agent).unwrap().prompts[&j.qid].contains("Blank on a phone"));
    assert!(t.p(id).talk.iter().any(|l| l.text.contains("goes back to")), "and the talk says so");
}

#[test]
fn the_chief_says_so_when_nothing_starts() {
    let (mut t, id) = one_built("chief-over");
    t.app.wrap_up_project(id);
    t.chief_says(id, "{\"have\": \"A page.\"}");
    assert_eq!(t.p(id).state, State::Finished);
    // a line that was proven, in a project that's over
    t.app.projects.get_mut(id).unwrap().item_mut(1).unwrap().st = St::Proven;
    t.app.project_say(id, "The page is blank");
    t.app.tick_projects();
    t.chief_says(id, "{\"reply\": \"Kit will fix it.\", \"fix\": [{\"n\": 1, \"what\": \"Blank\"}]}");
    assert!(t.p(id).work_job.is_none());
    assert!(t.p(id).talk.iter().any(|l| l.text.contains("Nothing has started")), "{:?}", t.p(id).talk);
}

#[test]
fn a_changed_line_starts_its_counts_over_and_an_answered_ask_does_not() {
    let (mut t, id) = one_built("counts");
    let j = t.p(id).work_job.clone().unwrap();
    t.end(&j, &format!("{{\"result\": \"needs_person\", {WANTS}}}"), None);
    let a = t.open(id)[0].id;
    t.app.answer_ask(id, a, Reply::Done, "").unwrap();
    assert_eq!(t.p(id).item(1).unwrap().rounds, 2, "a build and a test");
    let p = t.app.projects.get_mut(id).unwrap();
    p.apply(&Change { edit: vec![(1, "The page opens fast".into(), String::new())], ..Default::default() });
    let x = p.item(1).unwrap();
    assert_eq!((x.rounds, x.voids, x.tried.len()), (0, 0, 0));
}

#[test]
fn a_fix_in_the_persons_own_folder_is_tested_though_the_copy_shows_nothing() {
    let (mut t, id) = one_built("own-folder");
    let from = t.dir.join("theirs");
    std::fs::create_dir_all(&from).unwrap();
    t.app.projects.get_mut(id).unwrap().inputs.push(Input { name: "theirs".into(), kind: InputKind::Folder, from: from.to_string_lossy().into(), copy: String::new(), about: String::new(), used_for: String::new(), may_change: true, before: String::new() });
    let j = t.p(id).work_job.clone().unwrap();
    t.end(&j, "{\"result\": \"not_working\", \"problems\": [\"The page is blank\"]}", None);
    let j = t.p(id).work_job.clone().unwrap();
    t.end(&j, "{\"done\": true, \"made\": \"mended it in your folder\"}", None);
    assert_eq!(t.p(id).work_job.as_ref().unwrap().kind, JobKind::Test(1));
}

// ------------------------------------------------ what each agent is given

impl Team {
    pub fn asked_of(&self, id: u64) -> String {
        let j = self.p(id).work_job.clone().expect("a step runs");
        self.app.agent_by_id(j.agent).unwrap().prompts[&j.qid].clone()
    }
}

#[test]
fn a_long_line_is_kept_whole_in_the_plan_and_in_a_change() {
    let mut t = team("long");
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.chief_says(id, "{}");
    let (b, te) = (t.h(t.build), t.h(t.test));
    let long = format!("The page shows {} and the last word is saffron", "every mug with its price and its glaze, ".repeat(8));
    let how = format!("{} and look for turmeric", "Open the page, count the mugs, compare the prices. ".repeat(20));
    t.chief_says(id, &format!("{{\"items\": [{{\"text\": \"{long}\", \"test\": \"{how}\", \"builder\": \"{b}\", \"tester\": \"{te}\"}}], \"team\": [{{\"agent\": \"{b}\", \"builds\": true}}, {{\"agent\": \"{te}\", \"tests\": true}}]}}"));
    assert!(t.p(id).item(1).unwrap().text.ends_with("saffron"));
    assert!(t.p(id).item(1).unwrap().test.ends_with("turmeric"));
    t.app.approve_project(id).unwrap();
    t.app.project_say(id, "Say it better");
    t.app.tick_projects();
    let new = long.replace("saffron", "cardamom");
    t.chief_says(id, &format!("{{\"reply\": \"Yes.\", \"change\": {{\"why\": \"clearer\", \"edit\": [{{\"n\": 1, \"text\": \"{new}\", \"test\": \"\"}}]}}}}"));
    t.app.answer_change(id, true);
    assert!(t.p(id).item(1).unwrap().text.ends_with("cardamom"));
}

#[test]
fn the_builder_gets_what_the_tester_saw_also_after_the_line_changed() {
    let (mut t, id) = one_built("saw");
    let j = t.p(id).work_job.clone().unwrap();
    t.writes(id, &[("proof/what-the-page-has.md", "the list is called shelf")]);
    let fail = "{\"result\": \"not_working\", \"problems\": [\"No mug is found\"], \"checks\": [{\"did\": \"Looked at the live list\", \"saw\": \"It is called shelf now\", \"quote\": \"ol.shelf 8\"}]}";
    t.end(&j, fail, None);
    let said = t.asked_of(id);
    assert!(said.contains("ol.shelf 8") && said.contains("It is called shelf now") && said.contains("proof/what-the-page-has.md"), "{said}");
    // a reworded line still comes with what was found
    t.app.projects.get_mut(id).unwrap().change = Some(Change { id: 5, edit: vec![(1, "The page opens and shows mugs".into(), String::new())], ..Default::default() });
    t.app.answer_change(id, true);
    t.app.tick_projects();
    let said = t.asked_of(id);
    assert!(said.contains("The person changed this line") && said.contains("ol.shelf 8") && said.contains("No mug is found"), "{said}");
}

#[test]
fn what_the_person_says_in_the_talk_reaches_whoever_builds_and_tests() {
    let (mut t, id) = one_built("told");
    t.app.project_say(id, "I counted them on the real page and it says 0 for shelf");
    t.app.tick_projects();
    t.chief_says(id, "{\"reply\": \"Thank you.\"}");
    let j = t.p(id).work_job.clone().unwrap();
    t.end(&j, "{\"result\": \"not_working\", \"problems\": [\"No mug is found\"]}", None);
    assert!(t.asked_of(id).contains("it says 0 for shelf"), "the builder");
    t.builds(id, 1, &[("work/index.html", "two")]);
    assert!(t.asked_of(id).contains("it says 0 for shelf"), "the tester");
}

#[test]
fn a_line_whose_middle_step_is_dropped_still_waits_for_what_came_before() {
    let mut t = team("chain");
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.plan(id);
    let p = t.app.projects.get_mut(id).unwrap();
    p.items.insert(2, Item { n: 9, text: "The mugs ship".into(), test: "Order one".into(), builder: t.build, tester: t.test, after: vec![2], ..Default::default() });
    t.app.approve_project(id).unwrap();
    let p = t.app.projects.get_mut(id).unwrap();
    p.item_mut(2).unwrap().st = St::LeftOut;
    assert!(!p.ready(p.item(9).unwrap()), "line 1 isn't proven, and 9 needed it through 2");
    p.item_mut(1).unwrap().st = St::Proven;
    assert!(p.ready(p.item(9).unwrap()));
}

#[test]
fn everyone_is_told_what_they_can_reach() {
    let mut t = team("reach");
    for a in &mut t.app.agents {
        a.web = a.id == t.test;
    }
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.chief_says(id, "{}");
    let j = t.p(id).chief_job.clone().unwrap();
    let said = t.app.agent_by_id(j.agent).unwrap().prompts[&j.qid].clone();
    let line = |id: u64| said.lines().find(|l| l.contains(&t.h(id))).unwrap().to_string();
    assert!(line(t.test).contains("has a browser") && line(t.build).contains("no browser"), "{said}");
    assert!(said.contains("can't do here"), "and what nobody can test");
    assert!(said.contains("a browser of its own"), "and the way round it, once commands are allowed");
    assert!(said.contains("more than fits on one screen"), "a small sample hides what a real one has");
    let (b, te) = (t.h(t.build), t.h(t.test));
    t.chief_says(id, &format!("{{\"items\": [{{\"text\": \"The page opens\", \"builder\": \"{b}\", \"tester\": \"{te}\"}}], \"team\": [{{\"agent\": \"{b}\", \"builds\": true}}, {{\"agent\": \"{te}\", \"tests\": true}}]}}"));
    t.app.approve_project(id).unwrap();
    t.app.tick_projects();
    let said = t.asked_of(id);
    assert!(said.contains("You have no browser") && said.contains("only with the person's yes"), "{said}");
    t.app.projects.get_mut(id).unwrap().commands = true;
    t.builds(id, 1, &[("work/index.html", "one")]);
    let said = t.asked_of(id);
    assert!(said.contains("You have a browser") && said.contains("You may run commands"), "{said}");
}

#[test]
fn done_without_a_word_isnt_passed_on_as_a_result() {
    let (mut t, id) = one_built("done");
    for (words, want) in [("", "gave no result"), ("It says 8", "It says 8")] {
        let j = t.p(id).work_job.clone().unwrap();
        t.end(&j, &format!("{{\"result\": \"needs_person\", {WANTS}}}"), None);
        let a = t.open(id)[0].id;
        t.app.answer_ask(id, a, Reply::Done, words).unwrap();
        t.app.tick_projects();
        assert!(t.asked_of(id).contains(want), "{}", t.asked_of(id));
    }
}

#[test]
fn a_report_says_how_much_was_left_out() {
    let (mut t, id) = one_built("left-out");
    t.app.wrap_up_project(id);
    t.chief_says(id, "{\"have\": \"A page nobody has proven.\"}");
    let report = std::fs::read_to_string(t.p(id).folder.join("report.md")).unwrap();
    assert!(report.contains("0 of 3 proven, 3 left out"), "{report}");
}

// ------------------------------------------------------- the stand-in project

/// How a stand-in agent answers: from what it was told, and nothing else.
struct Acts {
    /// The builder mends it once it's told what the real page has.
    learns: bool,
    /// The tester can reach the page only after the person helped.
    blind: bool,
    /// The builder is refused a command it needs.
    refused: bool,
}

/// Runs a project to its end with scripted agents. The person presses the
/// first button on every card and writes nothing, as people do. Returns how
/// many steps it took.
fn play(tag: &str, acts: Acts) -> (Team, u64, usize) {
    let mut t = team(tag);
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.plan(id);
    t.app.approve_project(id).unwrap();
    t.app.tick_projects();
    let mut helped = !acts.blind;
    for step in 0..60 {
        let p = t.p(id);
        if p.state == State::Reporting || p.state == State::Finished || p.open_asks().any(|a| a.kind == AskKind::Stuck) {
            return (t, id, step);
        }
        let Some(j) = p.work_job.clone() else {
            let a = t.open(id).first().cloned().expect("it either works or asks: it never just sits there");
            let r = if matches!(a.kind, AskKind::Allow { .. }) { Reply::AllowAll } else { Reply::Done };
            helped |= a.kind == AskKind::Do;
            t.app.answer_ask(id, a.id, r, "").unwrap();
            t.app.tick_projects();
            continue;
        };
        let said = t.asked_of(id);
        match j.kind {
            JobKind::Build(n) => {
                if acts.refused && !t.p(id).commands {
                    t.app.projects.asked(j.qid, "Run a command".into(), "node work/check.js".into(), "Bash(node work/check.js)".into());
                }
                // a first guess, and the right one only from what the tester saw
                let right = n != 1 || (acts.learns && said.contains("ol.shelf 8"));
                t.writes(id, &[(&format!("work/part{n}.js"), &format!("{} {step}", if right { "shelf" } else { "a guess" }))]);
                t.end(&j, &format!("{{\"done\": true, \"made\": \"part {n}\", {WANTS}}}"), None);
            }
            JobKind::Test(n) => {
                let folder = t.p(id).folder.clone();
                let good = std::fs::read_to_string(folder.join("work/part1.js")).unwrap().contains("shelf");
                t.app.projects.did(j.qid, "c".into(), "mcp__browser__browser_navigate".into(), "http://localhost".into());
                t.app.projects.got(j.qid, "c", false, "ol.shelf 8".into());
                if !helped {
                    t.end(&j, &format!("{{\"result\": \"needs_person\", {WANTS}}}"), None);
                } else if n == 1 && !good {
                    t.end(&j, &format!("{{\"result\": \"not_working\", \"problems\": [\"No mug is found\"], \"checks\": [{{\"did\": \"Looked\", \"saw\": \"8 on the shelf\", \"quote\": \"ol.shelf 8\"}}], {WANTS}}}"), None);
                } else {
                    t.end(&j, "{\"result\": \"works\", \"checks\": [{\"did\": \"Looked\", \"saw\": \"8 mugs\", \"quote\": \"ol.shelf 8\"}]}", None);
                }
            }
            _ => unreachable!(),
        }
    }
    panic!("60 steps and neither proven nor a question: {:?}", t.p(id).items);
}

#[test]
fn a_stand_in_project_with_everything_against_it_ends_in_proven_work() {
    let (t, id, steps) = play("standin", Acts { learns: true, blind: true, refused: true });
    let p = t.p(id);
    assert!(p.all_proven(), "{:?} {:?}", p.items, t.open(id));
    assert!(p.commands, "the refused command reached the person");
    assert!(steps <= 14, "{steps} steps");
}

#[test]
fn a_stand_in_project_that_cant_work_ends_in_a_clear_question() {
    let (t, id, steps) = play("standin-no", Acts { learns: false, blind: true, refused: true });
    let a = t.open(id).into_iter().find(|a| a.kind == AskKind::Stuck).expect("a question");
    assert!(a.items == [1] && a.why.contains("No mug is found") && a.why.contains("cost"), "{}", a.why);
    assert!(t.p(id).work_job.is_none());
    assert!(steps <= 14, "{steps} steps");
}
