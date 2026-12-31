//! What's tried before the start, and the one question about commands. The
//! browser is a stand-in script; nothing here reaches the internet.

use std::path::{Path, PathBuf};

use crate::model::*;
use crate::project_run::Reply;
use crate::project_try::*;
use crate::projects::*;
use crate::projects_tests::*;

/// A plan of two stages, one line each, with these needs.
fn plan_with(t: &Team, needs: &str) -> String {
    let (b, te) = (t.h(t.build), t.h(t.test));
    let item = |n: u32| format!("{{\"text\": \"Part {n} works\", \"test\": \"Use it\", \"stage\": {n}, \"builder\": \"{b}\", \"tester\": \"{te}\"}}");
    format!("{{\"items\": [{}, {}], \"stages\": [{{\"proves\": \"It can work\"}}, {{\"proves\": \"All of it\"}}], \"team\": [{{\"agent\": \"{b}\", \"builds\": true}}, {{\"agent\": \"{te}\", \"tests\": true}}], \"needs\": [{needs}]}}", item(1), item(2))
}
fn planned(tag: &str, needs: impl Fn(&Team) -> String, prep: impl Fn(&mut Team)) -> (Team, u64) {
    let mut t = team(tag);
    prep(&mut t);
    let id = start(&mut t, CheckIn::OnlyStuck);
    t.chief_says(id, "{}");
    let plan = plan_with(&t, &needs(&t));
    t.chief_says(id, &plan);
    assert_eq!(t.p(id).state, State::Plan, "{:?}", t.p(id).trouble);
    (t, id)
}
impl Team {
    fn trial(&self, id: u64, agent: u64, need: impl Fn(&Need) -> bool) -> Trial {
        self.p(id).trials.iter().find(|t| t.agent == agent && need(&t.need)).cloned().unwrap_or_else(|| panic!("not on the list: {:?}", self.p(id).trials))
    }
    /// Frames go by until this is so.
    fn until(&mut self, what: &str, ok: impl Fn(&Team) -> bool) {
        let from = std::time::Instant::now();
        while !ok(self) {
            assert!(from.elapsed().as_secs() < 20, "it never came to this: {what}. {:?}", self.app.projects.list[0].trials);
            std::thread::sleep(std::time::Duration::from_millis(5));
            self.app.tick_projects();
        }
    }
    fn settled(&mut self, id: u64) {
        self.until("everything tried", |t| !t.p(id).trying());
    }
}

/// A stand-in browser server. What `page` holds is what it shows, and each
/// request is written to `log`.
fn stand_in(dir: &Path, page: &str) -> (PathBuf, Vec<String>) {
    use std::os::unix::fs::PermissionsExt;
    let f = dir.join("browser.sh");
    std::fs::write(dir.join("page"), page).unwrap();
    std::fs::write(&f, r####"#!/bin/sh
d=$(dirname "$0")
u=about:blank
while IFS= read -r l; do
  printf '%s\n' "$l" >> "$d/log"
  case "$l" in *'"id":'*) ;; *) continue;; esac
  id=$(printf '%s' "$l" | sed -E 's/.*"id":([0-9]+).*/\1/')
  case "$l" in *browser_navigate*) u=$(printf '%s' "$l" | sed -E 's/.*"url":"([^"]*)".*/\1/');; esac
  case "$l" in
    *nowhere*browser_navigate*) printf '{"jsonrpc":"2.0","id":%s,"result":{"isError":true,"content":[{"type":"text","text":"### Error\\nError: page.goto: net::ERR_NAME_NOT_RESOLVED at it"}]}}\n' "$id"; continue;;
  esac
  printf '{"jsonrpc":"2.0","id":%s,"result":{"content":[{"type":"text","text":"### Page\\n- Page URL: %s\\n- Page Title: Shelf\\n### Snapshot\\n%s"}]}}\n' "$id" "$u" "$(cat "$d/page")"
done
"####).unwrap();
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
    (f, Vec::new())
}
const OUT: &str = "- button \\\"Log in\\\" [ref=e1]";
const IN: &str = "- heading \\\"Your shelf\\\" [ref=e1]";

/// The tester needs a page it's signed in to.
fn page_plan(tag: &str, url: &str, page: &str) -> (Team, u64) {
    planned(
        tag,
        |t| format!("{{\"agent\": \"{}\", \"items\": [1], \"pages\": [{{\"url\": \"{url}\", \"signed_in\": true}}]}}", t.h(t.test)),
        |t| {
            t.app.agents.iter_mut().for_each(|a| {
                a.web = true;
                a.permission = Permission::Workspace;
            });
            t.app.tool_tries.server = Some(stand_in(&t.dir.clone(), page));
        },
    )
}
fn page(n: &Need) -> bool {
    matches!(n, Need::Page { .. })
}

#[test]
fn the_folder_and_the_engines_are_tried_and_one_answer_does_for_the_same_engine() {
    let (mut t, id) = planned("try-all", |_| String::new(), |t| {
        for k in [1, 2] {
            t.app.agents[k].model = "opus".into();
        }
    });
    let f = t.trial(id, 0, |n| *n == Need::Folder);
    assert_eq!(f.found, Found::Worked, "{f:?}");
    assert!(std::fs::read_dir(&t.p(id).folder).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().contains("rookery-try")), "nothing is left behind");
    assert!(t.app.approve_project(id).unwrap_err().contains("still trying"));
    // one small job, which can only read, and can't cost much
    let j = t.p(id).try_job.clone().unwrap();
    assert_eq!(j.agent, t.build);
    let r = t.app.projects.run_for(j.qid).unwrap();
    assert!(r.reads_only && r.permission == Permission::Ask);
    assert_eq!(t.app.job_budgets[&j.qid], TRY_USD);
    let before = t.p(id).spent();
    t.answers(id);
    let (b, te) = (t.trial(id, t.build, |n| *n == Need::Engine), t.trial(id, t.test, |n| *n == Need::Engine));
    assert_eq!((b.found, te.found, t.p(id).try_job.is_none()), (Found::Worked, Found::Worked, true));
    assert!(b.why.contains("answered") && te.why.contains("Same engine and model"), "{te:?}");
    assert!((t.p(id).spent() - before - 0.25).abs() < 1e-9 && t.p(id).tries_cost().0 == 0.25, "counted, and only once");
    t.app.approve_project(id).unwrap();
    assert!(std::fs::read_to_string(t.p(id).folder.join("plan.md")).unwrap().contains("What Rookery tried"));
}

#[test]
fn an_engine_that_fails_holds_the_yes_until_its_put_right_or_approved_knowingly() {
    let bad = |t: &mut Team| t.app.agents[1].model = "opus".into();
    let (mut t, id) = planned("try-bad", |_| String::new(), bad);
    let j = t.p(id).try_job.clone().unwrap();
    t.end(&j, "", Some("Claude Code is signed out"));
    let e = t.trial(id, t.build, |n| *n == Need::Engine);
    assert!(e.found == Found::Failed && e.why.contains("signed out") && e.items == [1, 2, 3], "{e:?}");
    assert!(t.app.approve_project(id).unwrap_err().contains("approve anyway"));
    assert_eq!(t.p(id).state, State::Plan);
    t.app.try_again(id, Some(e.id));
    t.app.tick_projects();
    t.answers(id);
    t.app.approve_project(id).unwrap();
    // knowingly: it's kept with the plan, and whoever works is told
    let (mut t, id) = planned("try-anyway", |_| String::new(), bad);
    let j = t.p(id).try_job.clone().unwrap();
    t.end(&j, "", Some("Claude Code is signed out"));
    t.app.approve_anyway(id).unwrap();
    t.app.tick_projects();
    assert!(t.p(id).history.iter().any(|h| h.1.contains("starting without") && h.1.contains("signed out")));
    assert!(t.asked_of(id).contains("wasn't in reach then"));
}

#[test]
fn a_paused_agent_isnt_tried_and_a_silent_one_is_given_up_on() {
    let (t, id) = planned("try-paused", |_| String::new(), |t| {
        t.app.agents[1].model = "opus".into();
        t.app.agents[1].session = SessionState::Paused;
    });
    let e = t.trial(id, t.build, |n| *n == Need::Engine);
    assert!(e.found == Found::Untried && e.why.contains("paused"), "{e:?}");
    let (mut t, id) = planned("try-silent", |_| String::new(), |t| t.app.agents[1].model = "opus".into());
    let q = t.p(id).try_job.clone().unwrap().qid;
    t.app.projects.get_mut(id).unwrap().try_job.as_mut().unwrap().at -= 1000;
    t.app.tick_projects();
    assert_eq!(t.trial(id, t.build, |n| *n == Need::Engine).found, Found::Failed);
    assert!(t.p(id).try_job.is_none() && !t.app.job_alive(t.build, q), "and its job is stopped");
}

#[test]
fn a_program_from_the_plan_is_looked_up_and_never_run() {
    let dir = std::env::temp_dir().join(format!("rookery-prog-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let put = |name: &str, does: &str, mode: u32| {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(dir.join(name), format!("#!/bin/sh\n{does}\n")).unwrap();
        std::fs::set_permissions(dir.join(name), std::fs::Permissions::from_mode(mode)).unwrap();
    };
    let ran = dir.join("ran");
    put("wipe-it", &format!("touch '{}'", ran.display()), 0o755);
    put("node", "[ \"$1\" = --version ] && echo v24.0.0", 0o755);
    put("ffmpeg", "echo broken >&2; exit 3", 0o755);
    put("plain", "", 0o644);
    let look = |n: &str| program_try(n, dir.as_os_str());
    assert_eq!(look("wipe-it").0, Found::Worked);
    assert!(look("wipe-it").1.contains("didn't start it") && !ran.exists(), "only looked up");
    assert!(look("node").0 == Found::Worked && look("node").1.contains("v24.0.0"));
    assert!(look("ffmpeg").0 == Found::Failed && look("ffmpeg").1.contains("broken"));
    assert_eq!((look("plain").0, look("not-there").0), (Found::Failed, Found::Failed));
    for bad in ["../wipe-it", "/bin/ls", "-rf", "node; rm x", ""] {
        assert_eq!(look(bad).0, Found::Untried, "{bad}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_signed_out_page_is_found_and_the_person_signs_in_there_before_the_start() {
    let (mut t, id) = page_plan("try-page", "https://user:pw@shelf.example.com/list?do=delete#x", OUT);
    t.settled(id);
    assert_eq!(t.trial(id, t.test, |n| *n == Need::Browser).found, Found::Worked);
    let p = t.trial(id, t.test, page);
    assert!(p.found == Found::Person && p.why.contains("Log in") && p.items == [1], "{p:?}");
    assert_eq!(t.p(id).unmet_for(1).unwrap().id, p.id);
    assert!(t.p(id).unmet_for(2).is_none(), "only the line that needs it");
    let log = || std::fs::read_to_string(t.dir.join("log")).unwrap();
    assert!(log().contains("https://shelf.example.com/list\"") && !log().contains("pw@") && !log().contains("do=delete"), "the plain address only: {}", log());
    // it opens once more, and stays open for the sign-in
    let dir = t.dir.clone();
    t.until("the first window closed", |t| t.app.tool_tries.look.is_none());
    while t.app.look_closing() {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    t.app.open_to_sign_in(id, p.id).unwrap();
    assert!(t.app.signing_in(p.id).is_some());
    t.app.signed_in_now(p.id);
    t.until("it looked again", |t| t.app.signing_in(p.id).is_some_and(|l| !l.again));
    assert_eq!(t.trial(id, t.test, page).found, Found::Person, "pressing the button isn't proof");
    std::fs::write(dir.join("page"), IN).unwrap();
    t.app.signed_in_now(p.id);
    t.until("it saw the sign-in", |t| t.trial(id, t.test, page).found == Found::Worked);
    assert!(t.app.signing_in(p.id).is_none(), "and the window closes");
    t.app.approve_project(id).unwrap();
    // no step starts while a browser of ours still holds the profile
    t.until("the work starts", |t| t.p(id).work_job.is_some());
    assert!(!t.app.look_closing());
}

#[test]
fn a_page_that_doesnt_open_or_isnt_public_says_so_with_what_the_browser_said() {
    let (mut t, id) = page_plan("try-gone", "https://nowhere.example.com/", IN);
    t.settled(id);
    let p = t.trial(id, t.test, page);
    assert!(p.found == Found::Failed && p.why.contains("ERR_NAME_NOT_RESOLVED"), "{p:?}");
    let (mut t, id) = page_plan("try-local", "http://localhost:3000/admin", IN);
    t.settled(id);
    let p = t.trial(id, t.test, page);
    assert!(p.found == Found::Untried && p.why.contains("public pages"), "{p:?}");
    assert!(!std::fs::read_to_string(t.dir.join("log")).unwrap().contains("localhost"));
}

#[test]
fn an_agent_that_asks_first_or_has_no_browser_isnt_sent_anywhere() {
    let needs = |t: &Team| format!("{{\"agent\": \"{}\", \"items\": [1], \"pages\": [\"https://shelf.example.com/\"]}}", t.h(t.test));
    let (mut t, id) = planned("try-ask", needs, |t| {
        t.app.tool_tries.server = Some(stand_in(&t.dir.clone(), IN));
        t.app.agents[2].web = true;
        t.app.agents[2].permission = Permission::Ask;
    });
    t.settled(id);
    let p = t.trial(id, t.test, page);
    assert!(p.found == Found::Untried && p.why.contains("asks before"), "{p:?}");
    t.app.try_again(id, Some(p.id));
    t.app.tick_projects();
    t.settled(id);
    assert_eq!(t.trial(id, t.test, page).found, Found::Worked, "after the person's own press");
    let (mut t, id) = planned("try-noweb", needs, |t| {
        t.app.tool_tries.server = Some(stand_in(&t.dir.clone(), IN));
        t.app.agents[2].web = false;
        t.app.agents[2].permission = Permission::Workspace;
    });
    t.settled(id);
    assert_eq!((t.trial(id, t.test, |n| *n == Need::Browser).found, t.trial(id, t.test, page).found), (Found::Failed, Found::Failed));
    let who = t.test;
    t.app.give_browser(id, who);
    t.settled(id);
    assert_eq!(t.trial(id, t.test, page).found, Found::Worked);
}

#[test]
fn signed_in_or_not_is_read_from_the_page_itself() {
    let u = "https://shelf.example.com/";
    for out in ["- button \"Log in\" [ref=e2]", "  - link \"Sign in to Shelf\" [ref=e2]", "- textbox \"Password\" [ref=e2]", "- link \"Logga in\" [ref=e9]"] {
        assert!(signed_out(u, out).is_some(), "{out}");
    }
    for fine in ["- button \"Log out\" [ref=e2]", "- text: Log in is easy", "- link \"Login history and the devices you have used lately\" [ref=e1]", "- heading \"Your shelf\""] {
        assert!(signed_out(u, fine).is_none(), "{fine}");
    }
    assert!(signed_out("https://accounts.example.com/x", "").is_some() && signed_out("https://example.com/login?next=1", "").is_some());
    assert!(signed_out("https://example.com/blog/login-tips", "").is_none());
    for (a, b) in [("ftp://x.com", None), ("javascript:alert(1)", None), ("https://a.com/x?token=1#y", Some("https://a.com/x")), ("HTTPS://me:pw@a.com", Some("https://a.com/"))] {
        assert_eq!(plain_address(a).as_deref(), b, "{a}");
    }
}

#[test]
fn a_new_plan_or_a_new_team_is_tried_for_what_it_needs_now() {
    let needs = |t: &Team| format!("{{\"agent\": \"{}\", \"items\": [1], \"programs\": [\"surely-not-here\"]}}", t.h(t.build));
    let (mut t, id) = planned("try-team", needs, |_| {});
    t.settled(id);
    assert_eq!(t.trial(id, t.build, |n| matches!(n, Need::Program(_))).found, Found::Failed);
    // someone else builds: it's their need now
    let (old, new) = (t.build, t.app.agents[3].id);
    t.app.agents[3].provider = crate::providers::Provider::Claude;
    let p = t.app.projects.get_mut(id).unwrap();
    p.team.retain(|m| m.agent != old);
    p.team.push(Member { agent: new, job: "Builds".into(), builds: true, tests: false, mine: true });
    p.settle_team();
    t.app.tick_projects();
    t.settled(id);
    assert_eq!(t.trial(id, new, |n| matches!(n, Need::Program(_))).found, Found::Failed);
    assert!(t.p(id).trials.iter().all(|x| x.agent != old));
    // the chief hears what was missing when the plan has to change
    t.app.replan(id, "Do it without that program");
    let j = t.p(id).chief_job.clone().unwrap();
    let said = t.app.agent_by_id(t.chief).unwrap().prompts[&j.qid].clone();
    assert!(said.contains("surely-not-here") && said.contains("Do it without that program"));
    let plan = plan_with(&t, "").replace(&t.h(old), &t.h(new));
    t.chief_says(id, &plan);
    assert!(t.p(id).unmet().count() == 0, "{:?}", t.p(id).trials);
    t.app.approve_project(id).unwrap();
}

// ------------------------------------------------------------ commands

fn commands_plan(tag: &str) -> (Team, u64) {
    planned(tag, |t| format!("{{\"agent\": \"{}\", \"items\": [1], \"commands\": [\"node work/check.js\"]}}", t.h(t.build)), |_| {})
}
fn refuse(t: &mut Team, j: &Job, cmd: &str) {
    t.app.projects.asked(j.qid, RUNS.into(), cmd.into(), format!("Bash({cmd})"));
}

#[test]
fn commands_are_asked_about_once_with_the_plan_and_nothing_is_chosen_beforehand() {
    let (mut t, id) = commands_plan("cmd-yes");
    let p = t.p(id);
    assert!(p.commands_open() && !p.commands && p.commands_said.is_none());
    assert_eq!(p.commands_for(), [(t.build, vec![1], vec!["node work/check.js".to_string()])]);
    assert!(t.app.approve_project(id).unwrap_err().contains("commands") && t.app.approve_anyway(id).is_err(), "not even anyway");
    t.app.choose_commands(id, true);
    t.app.approve_project(id).unwrap();
    t.app.tick_projects();
    let j = t.p(id).work_job.clone().unwrap();
    assert_eq!(t.app.projects.run_for(j.qid).unwrap().permission, Permission::Full);
    assert!(t.p(id).history[0].1.contains("with commands"));
    // the chief still only reads
    t.app.project_say(id, "Hello");
    t.app.tick_projects();
    let c = t.p(id).chief_job.clone().unwrap();
    assert_eq!(t.app.projects.run_for(c.qid).unwrap().permission, Permission::Ask);
}

#[test]
fn a_no_to_commands_is_kept_and_comes_back_as_one_card_for_all_lines() {
    let (mut t, id) = commands_plan("cmd-no");
    t.app.choose_commands(id, false);
    t.settled(id);
    t.app.approve_project(id).unwrap();
    t.app.tick_projects();
    let p = t.p(id);
    assert!(p.goes_without_commands(1) && !p.goes_without_commands(2), "the line is marked");
    assert!(t.asked_of(id).contains("said no to commands"));
    // it ends well although one was refused: no card at all
    let j = t.p(id).work_job.clone().unwrap();
    refuse(&mut t, &j, "node work/check.js");
    t.writes(id, &[("work/a.js", "1")]);
    t.end(&j, "{\"done\": true, \"made\": \"a page\"}", None);
    assert!(t.open(id).is_empty(), "{:?}", t.open(id));
    // the test can't go on without: one card, and it isn't "may I run this"
    let j = t.p(id).work_job.clone().unwrap();
    refuse(&mut t, &j, "node work/check.js");
    t.end(&j, "{\"result\": \"needs_person\"}", None);
    let a = t.open(id);
    assert!(a.len() == 1 && a[0].kind == AskKind::NoCommands && a[0].why.contains("node work/check.js"), "{a:?}");
    assert!(t.p(id).work_job.is_none(), "stage 2 doesn't start");
    // another line with the same trouble joins the same card
    let who = t.build;
    assert!(t.app.no_commands(0, 2, who, &[(RUNS.into(), "npm test".into(), String::new())], ""));
    let a = t.open(id);
    assert_eq!((a.len(), a[0].items.clone()), (1, vec![1, 2]));
    // changed their mind: under way again, from where it was
    t.app.answer_ask(id, a[0].id, Reply::AllowAll, "").unwrap();
    assert!(t.p(id).commands && t.p(id).commands_said == Some(true) && t.open(id).is_empty());
    t.app.tick_projects();
    assert_eq!(t.p(id).work_job.as_ref().unwrap().kind, JobKind::Test(1));
}

#[test]
fn saying_no_later_stops_the_step_that_still_could() {
    let (mut t, id) = commands_plan("cmd-off");
    t.app.choose_commands(id, true);
    t.app.approve_project(id).unwrap();
    t.app.tick_projects();
    let j = t.p(id).work_job.clone().unwrap();
    t.app.choose_commands(id, false);
    assert!(t.p(id).work_job.is_none() && !t.app.job_alive(j.agent, j.qid));
    t.app.tick_projects();
    let j = t.p(id).work_job.clone().unwrap();
    assert_eq!((j.kind, t.app.projects.run_for(j.qid).unwrap().permission), (JobKind::Build(1), Permission::Workspace));
}

#[test]
fn leaving_out_or_a_hint_settles_every_line_on_the_card() {
    for (reply, words, want) in [(Reply::LeaveOut, "", St::LeftOut), (Reply::TryAgain, "Do it by hand", St::Todo)] {
        let (mut t, id) = commands_plan(&format!("cmd-{}", words.len()));
        t.app.choose_commands(id, false);
        t.settled(id);
        t.app.approve_project(id).unwrap();
        t.app.tick_projects();
        let j = t.p(id).work_job.clone().unwrap();
        t.end(&j, "{\"done\": false, \"made\": \"It has to start a server\"}", None);
        let a = t.open(id);
        assert!(a.len() == 1 && a[0].kind == AskKind::NoCommands && a[0].why.contains("start a server"), "{a:?}");
        if words.is_empty() {
            assert!(t.app.answer_ask(id, a[0].id, Reply::TryAgain, "").is_err(), "another try needs another way");
        }
        t.app.answer_ask(id, a[0].id, reply, words).unwrap();
        assert_eq!(t.p(id).item(1).unwrap().st, want);
        t.app.tick_projects();
        if words.is_empty() {
            assert!(matches!(t.open(id)[0].kind, AskKind::Stage(1)), "nothing was proven, so stage 2 waits for a yes");
        } else {
            assert!(t.asked_of(id).contains("Do it by hand"));
        }
    }
}

#[test]
fn a_restart_goes_on_trying_and_loses_no_answer() {
    let (mut t, id) = planned("try-restart", |_| String::new(), |t| t.app.agents[1].model = "opus".into());
    let p = t.app.projects.get_mut(id).unwrap();
    let folder = p.trials.iter().position(|t| t.need == Need::Folder).unwrap();
    p.trials[folder].found = Found::Trying;
    let json = crate::persist::snapshot_json(&t.app);
    let mut back = App::demo();
    crate::persist::apply_json(&mut back, &json);
    let p = back.projects.get(id).unwrap();
    assert!(p.try_job.is_some() && p.trials[folder].found == Found::Waiting);
    // a job that didn't come back is asked for again
    let (a, q) = p.try_job.as_ref().map(|j| (j.agent, j.qid)).unwrap();
    back.agents.iter_mut().filter(|x| x.id == a).for_each(|x| x.queue.retain(|y| y.id != q));
    back.projects_restored();
    back.tick_projects();
    let p = back.projects.get(id).unwrap();
    assert!(p.try_job.as_ref().is_some_and(|j| j.qid != q), "{:?}", p.trials);
}

// ------------------------------------------------------------ the stand-in project

/// Everything against it: a page that's signed out before the start, a no to
/// commands, and agents that would rather begin with the second stage. The
/// person presses the first button on every card.
fn play(tag: &str, needs_command: bool) -> (Team, u64, usize) {
    let (mut t, id) = planned(
        tag,
        |t| format!("{{\"agent\": \"{}\", \"items\": [1], \"pages\": [{{\"url\": \"https://shelf.example.com/\", \"signed_in\": true}}], \"commands\": [\"node work/check.js\"]}}", t.h(t.test)),
        |t| {
            t.app.agents.iter_mut().for_each(|a| {
                a.web = true;
                a.permission = Permission::Workspace;
            });
            t.app.tool_tries.server = Some(stand_in(&t.dir.clone(), OUT));
        },
    );
    t.settled(id);
    assert_eq!(t.trial(id, t.test, page).found, Found::Person, "found before the start, not after hours");
    t.app.choose_commands(id, false);
    assert!(t.app.approve_project(id).is_err());
    std::fs::write(t.dir.join("page"), IN).unwrap();
    t.app.try_again(id, None);
    t.settled(id);
    t.app.approve_project(id).unwrap();
    let mut steps = 0;
    while steps < 40 {
        t.app.tick_projects();
        if t.app.look_closing() {
            std::thread::sleep(std::time::Duration::from_millis(5));
            continue;
        }
        let p = t.p(id);
        if p.state == State::Reporting || p.open_asks().any(|a| a.kind == AskKind::NoCommands) {
            return (t, id, steps);
        }
        assert!(p.item(2).unwrap().st == St::Todo || p.item(1).unwrap().st == St::Proven || p.item(1).unwrap().proof.is_some(), "stage 2 began before stage 1 was proven");
        let Some(j) = p.work_job.clone() else {
            let a = t.open(id).first().cloned().expect("it works or it asks");
            assert!(!matches!(a.kind, AskKind::Allow { .. }), "they said no to commands: {a:?}");
            t.app.answer_ask(id, a.id, Reply::Done, "").unwrap();
            continue;
        };
        steps += 1;
        match j.kind {
            JobKind::Build(n) => {
                refuse(&mut t, &j, "node work/check.js");
                // the first builder also starts on what isn't its turn
                t.writes(id, &[(&format!("work/part{n}.js"), "1"), ("work/part2-draft.js", "x")]);
                t.end(&j, "{\"done\": true, \"made\": \"a part, and a start on part 2\"}", None);
            }
            JobKind::Test(1) if needs_command => {
                refuse(&mut t, &j, "node work/check.js");
                t.end(&j, "{\"result\": \"needs_person\"}", None);
            }
            JobKind::Test(_) => {
                t.app.projects.did(j.qid, "c".into(), "mcp__browser__browser_navigate".into(), "https://shelf.example.com".into());
                t.app.projects.got(j.qid, "c", false, "8 on the shelf".into());
                t.end(&j, "{\"result\": \"works\", \"checks\": [{\"did\": \"Looked\", \"saw\": \"8\", \"quote\": \"8 on the shelf\"}]}", None);
            }
            _ => unreachable!(),
        }
    }
    panic!("40 steps and no end: {:?}", t.p(id).items);
}

#[test]
fn a_stand_in_project_with_a_failed_tool_and_a_no_ends_in_proven_work_or_one_question() {
    let (t, id, steps) = play("try-play", false);
    assert!(t.p(id).all_proven() && steps <= 8, "{steps} {:?}", t.p(id).items);
    let (t, id, steps) = play("try-play-no", true);
    let a = t.open(id);
    assert!(a.len() == 1 && a[0].items == [1] && steps <= 3, "{steps} {a:?}");
    assert_eq!(t.p(id).item(2).unwrap().st, St::Todo);
}
