//! Moving a project along: the chief's questions, plan, talk and report, and
//! one step at a time in the folder: build, test, fix, until every line on
//! the list is proven. See projects.rs for the rules.

use std::path::PathBuf;

use serde_json::Value;

use crate::flow::JobOut;
use crate::model::{App, QueueState};
use crate::projects::*;

/// What a person can answer to an `Ask`.
#[derive(Clone, PartialEq, Debug)]
pub enum Reply {
    /// Done, or carry on; with any words they added.
    Done,
    Yes,
    No,
    AllowOnce,
    /// Commands in this project's folder no longer ask.
    AllowAll,
    TryAgain,
    GiveTo(u64),
    LeaveOut,
    /// "I couldn't", with a reason if they gave one.
    Couldnt,
}

/// What the person does about a skill nobody has.
#[derive(Clone, PartialEq, Debug)]
pub enum Fill {
    /// Make the drafted agent, as it was or as they changed it.
    Create { name: String, job: String, told: String },
    Use(u64),
    Without,
}

/// What a new project starts from.
#[derive(Clone, Debug)]
pub struct Start {
    pub name: String,
    pub goal: String,
    pub chief: u64,
    pub mode: Mode,
    pub picked: Vec<Member>,
    pub check: CheckIn,
    pub max_usd: f64,
    /// The person's own folder; None makes a new one.
    pub folder: Option<PathBuf>,
    pub inputs: Vec<Input>,
}

const RULES: &str = "You work for the person in one of Rookery's projects. Stay inside this project's folder, which is where you are now. Don't message other agents: Rookery hands the work on. Nothing that sends, buys, publishes or deletes anything outside this folder: say that the person has to do it. Never write out a key or password.";

/// What no agent can do in a project, for whoever plans and tests.
const CANT: &str = "What agents can't do here: open the browser's own pages (such as chrome://extensions) or add an extension to it, use the person's own browser, use other apps on this Mac, or sign in to anything themselves. An agent with a browser can call ask_person_to_sign_in: the person then signs in, in the agent's own browser window, and the agent carries on from there. Files they can always read and change in the folder; commands run only with the person's yes, which Rookery asks for once, with the plan. With that yes, a test script can start a browser of its own, add an extension there and try it on a stand-in page.";
/// For everyone who builds or tests.
const HONEST: &str = "Don't build on a guess about something outside this folder, such as how a website, a service or a file format is made. Look at the real thing. If you can't, say in \"made\" or \"problems\" what you couldn't check. Test data made from the same guess proves nothing.\nOnly ask the person for what no agent can do. Never ask them to change, fix, delete or write down work in this folder. Say in \"kind\" what you need: \"do\" when doing it is enough, \"give\" for a key or a file, \"look\" when you need to know what they see, with the exact thing in \"tell\". When they couldn't do something, don't ask for it again: find another way.";

/// How an answer names a missing skill (see `hires_of`).
const MISSING: &str = "{\"skill\": \"words that fit after 'nobody here can', such as: edit video\", \"why\": \"what goes wrong without it\", \"items\": [4], \"name\": \"a short first name nobody here has\", \"job\": \"what this agent does, in one sentence that also fits other projects\", \"instructions\": \"how it should work and what it must watch for, in a few sentences\", \"builds\": true, \"tests\": false}";

impl App {
    fn pi(&self, id: u64) -> Option<usize> {
        self.projects.list.iter().position(|p| p.id == id)
    }
    pub fn name_of(&self, agent: u64) -> String {
        self.agent_by_id(agent).map(|a| a.name.clone()).unwrap_or_else(|| "Someone who left".into())
    }
    fn handle_of(&self, agent: u64) -> String {
        self.agent_by_id(agent).map(|a| format!("@{}", a.handle.trim_start_matches('@'))).unwrap_or_default()
    }
    fn agent_called(&self, handle: &str) -> Option<u64> {
        let h = handle.trim().trim_start_matches('@').to_lowercase();
        if h.is_empty() {
            return None;
        }
        self.agents.iter().filter(|a| !a.archived && a.provider.is_real()).find(|a| a.handle.trim_start_matches('@').to_lowercase() == h || a.name.to_lowercase() == h).map(|a| a.id)
    }

    /// Who leads by default: an agent whose role says so, else the first
    /// that can work.
    pub fn likely_chief(&self) -> Option<u64> {
        let real = || self.agents.iter().filter(|a| !a.archived && a.provider.is_real());
        let says = |a: &&crate::model::Agent| {
            let r = format!("{} {}", a.role, a.name).to_lowercase();
            r.contains("chief of staff") || r.contains("chief")
        };
        real().find(says).or_else(|| real().find(|a| ["coordinat", "manager", "lead", "organis", "organiz"].iter().any(|w| a.role.to_lowercase().contains(w)))).or_else(|| real().next()).map(|a| a.id)
    }

    // ---------------------------------------------------------- the start

    pub fn start_project(&mut self, s: Start) -> Result<u64, String> {
        if s.goal.trim().is_empty() {
            return Err("Say what should be done first.".into());
        }
        if self.agent_by_id(s.chief).is_none_or(|a| a.archived || !a.provider.is_real()) {
            return Err("Pick who leads it: an agent on a real engine.".into());
        }
        if s.max_usd <= 0.0 {
            return Err("Set how much it may spend, in dollars.".into());
        }
        self.seed_counter += 1;
        let id = self.seed_counter;
        let name = if s.name.trim().is_empty() { crate::truncate(s.goal.trim(), 40) } else { s.name.trim().to_string() };
        let mut p = Project::blank(id, &name, &s.goal, s.chief);
        p.mode = s.mode;
        p.check = s.check;
        p.max_usd = s.max_usd;
        p.inputs = s.inputs;
        p.team = s.picked.into_iter().filter(|m| m.agent != s.chief).take(TEAM_MAX - 1).collect();
        match s.folder {
            Some(f) => {
                if self.projects.list.iter().any(|o| o.state != State::Finished && (o.folder.starts_with(&f) || f.starts_with(&o.folder))) {
                    return Err("Another project already works in that folder. Pick another, or finish that one first.".into());
                }
                p.folder = f;
                p.own_folder = true;
            }
            None => p.folder = crate::project_files::free_folder(&name),
        }
        p.make_folder()?;
        let held = p.bring_in()?;
        if !held.is_empty() {
            p.log(format!("I left out {}: the name{} like a key or password. Add it yourself if I really need it.", crate::mail::names_list(&held.iter().take(4).cloned().collect::<Vec<_>>()), if held.len() == 1 { " looks" } else { "s look" }));
        }
        self.projects.list.push(p);
        let i = self.projects.list.len() - 1;
        self.ask_questions(i);
        Ok(id)
    }

    /// Give the chief a job. It never changes a file.
    pub(crate) fn chief_job(&mut self, i: usize, kind: JobKind, prompt: String) {
        let chief = self.projects.list[i].chief;
        // one job at a time: an older one is stopped, and what it cost counts
        if let Some(old) = self.projects.list[i].chief_job.take() {
            self.stop_job(old.agent, old.qid);
            self.settle_job(i, &old);
        }
        let heard = self.projects.list[i].talk.len();
        self.projects.list[i].trouble = None;
        match self.enqueue_task_shown(chief, &prompt, "Project", false) {
            Ok(qid) => {
                self.flow_jobs.insert(qid, JobOut::default());
                self.projects.list[i].chief_job = Some(Job { qid, agent: chief, kind, at: crate::mail::now_secs(), steps: Vec::new(), refused: Vec::new(), runs: Vec::new(), grants: Vec::new(), heard });
            }
            Err(e) => self.projects.list[i].trouble = Some(e),
        }
    }

    fn ask_questions(&mut self, i: usize) {
        let p = &mut self.projects.list[i];
        p.state = State::Reading;
        let prompt = format!(
            "{RULES}\n\nYou are the chief of staff for this project. You plan it, hand out the work and report. You don't build anything yourself, and you never change a file.\n\nThe goal, in the person's words:\n{}\n\n{}\n\nLook at what they gave, if anything. Then think about what you'd have to guess to plan this well. Ask at most three short questions, only where the answer changes the plan, each with two to four likely answers. Ask none if the goal is clear. Also say in a few words what each file is for.\n\nReply with only this JSON:\n{{\"questions\": [{{\"text\": \"...\", \"options\": [\"...\", \"...\"]}}], \"files\": [{{\"name\": \"...\", \"for\": \"...\"}}]}}",
            crate::guard::quote(&p.goal),
            p.given_list()
        );
        self.chief_job(i, JobKind::Questions, prompt);
    }

    /// The person answered the questions (or skipped them).
    pub fn questions_done(&mut self, id: u64) {
        let Some(i) = self.pi(id) else { return };
        if self.projects.list[i].state == State::Questions {
            self.projects.list[i].resent = 0;
            self.write_plan(i, "", "");
        }
    }

    /// Ask for the plan, or for a new one with the person's remarks.
    /// `faults` is what Rookery sends it back for.
    fn write_plan(&mut self, i: usize, remarks: &str, faults: &str) {
        self.stop_tries(i);
        let (chief, mode) = (self.projects.list[i].chief, self.projects.list[i].mode);
        let picked: Vec<Member> = self.projects.list[i].team.iter().filter(|m| m.mine).cloned().collect();
        let who: Vec<String> = self
            .agents
            .iter()
            .filter(|a| a.id != chief && !a.archived && a.provider.is_real())
            .filter(|a| mode != Mode::Mine || picked.iter().any(|m| m.agent == a.id))
            .map(|a| {
                let mine = if picked.iter().any(|m| m.agent == a.id) { " (the person wants them on it)" } else { "" };
                format!("- @{}: {}, {} [{}]{mine}", a.handle.trim_start_matches('@'), a.name, crate::truncate(a.role.trim(), 120), if a.web { format!("has a browser for web pages; runs on {}", self.runs_on(a.id)) } else { format!("no browser; runs on {}", self.runs_on(a.id)) })
            })
            .collect();
        let team_rule = match mode {
            Mode::Chief => "You pick the team from this list. Take only who's needed.",
            Mode::Mine => "The person picked this team. Use only these.",
            Mode::Mix => "Keep the ones the person wants on it, and fill in the rest from this list.",
        };
        let p = &mut self.projects.list[i];
        let mut old = String::new();
        if !p.items.is_empty() && !(remarks.is_empty() && faults.is_empty()) {
            let row = |x: &Item| format!("{}. {}{} (test: {})", x.n, if x.stage > 0 { format!("[stage {}] ", x.stage) } else { String::new() }, x.text, crate::truncate(&x.test, 300));
            old = format!("\nYour last plan:\n{}\n{}", p.items.iter().map(row).collect::<Vec<_>>().join("\n"), p.tried_part(0));
            if !remarks.is_empty() {
                old.push_str(&format!("\nWhat the person wants changed:\n{}\n", crate::guard::quote(remarks)));
            }
            if !faults.is_empty() {
                old.push_str(&format!("\n{}\nRookery sent it back before the person saw it. Change this, and keep everything else, also what the person asked for before:\n{faults}\n", p.said_lately()));
            }
        }
        let commands = match p.commands_said {
            Some(true) => " The person allows commands in this project.",
            Some(false) => " The person said no to commands in this project, so plan work and tests that need none, and say in the test what can't be shown that way.",
            None => "",
        };
        p.state = State::Planning;
        let prompt = format!(
            "{RULES}\n\nYou are the chief of staff for this project. Write the plan. The person reads it and approves it before anyone starts. You don't build or test anything yourself.\n\nThe goal, in the person's words:\n{goal}\n{known}\n{given}\n\nWho there is. {team_rule} At most {max} of them, because a team is {six} with you, and every agent you draft in \"missing\" takes one of those {max} places too.\n{who}\n{old}\nHow it works, so plan for it:\n- \"items\" is the list of what must be true when it's finished, in plain words the person would use. Each is something one agent can make in one go, and another can try out and see working or not. 3 to {items} items, in the order they should be made. One item is one thing: never several with \"and\", never a list of ten. The last is one full run from start to finish, by someone using the whole thing.\n- The work goes in stages, and nothing of a later stage starts until everything in the one before it is proven. Stage 1 is the smallest version that proves the hardest, riskiest part, on real content and as much of it as the person has: 1 to {first} items. If that can't work, nothing else matters, so don't start with what's easy. A later stage has {more} items at most. Give each item its \"stage\", and say in \"stages\" what each one proves, in under 12 words. A small project can be one stage.
- Vague wishes (\"nice\", \"fast\", \"professional\") become something that can be checked, with a number or a clear yes or no. What only the person can judge, such as taste, gets \"judge\": true.\n- \"test\" says exactly what the tester does and what they must see. Testing means using the thing: running it, opening it, sending it something. Set \"by_reading\": true only when reading really is the test, such as proofreading.\n- {CANT} So write each \"test\" as something the tester you name can really do with that. What only the person can try, put in \"yours\" with exact steps, and give the item a test an agent can do as well. Test with as much as the person will really have, so more than fits on one screen or one page: a small sample hides what's missing.\n- When the work depends on something outside the folder, such as a live website, whoever builds it needs a browser to look at it.\n- List in \"needs\" what each agent needs to do its items, for building and for testing: the programs it starts, by their plain names; whether it needs its browser; the pages it has to open, and whether it must be signed in there; and the commands it has to run, such as the one that starts the tests. Rookery tries these before the person says yes, and asks once about commands. Leave out what nobody needs, and never put a key or password there.{commands}
- Whoever builds an item can't test it. Pick testers whose role is testing. Give stage 1 to a strong model, not to a light one; when a strength is unknown, don't guess it. Say who builds and who tests.\n- Everyone in \"team\" builds or tests at least one item. Leave out anyone who'd have nothing to do.\n- \"after\" lists the numbers of the items it can't start without. Leave out what isn't really needed, so work can go on elsewhere.\n- Mark one item \"early\": true: the first point where the person could open the thing and try it.\n- \"yours\" is only what the agents truly can't do: accounts, payments, keys, signing, a choice that's the person's to make. Who is on the team and who does what never goes there: that's what \"team\" and \"missing\" are for. Give exact steps they can follow, how long it takes, and which items it holds up. A payment or anything live is tested in test mode only.\n- Everything the team makes goes in {work}.\n- Compare the work with what the agents are for. When an item needs a skill none of them has, don't quietly give it to someone unsuited: put the skill in \"missing\", with the items that need it and a draft of an agent who has it. The person decides whether to make that agent, use someone they have, or go without. Draft as few as you can: when one agent could have two of the missing skills, draft one agent for both. The team you list and your drafts together are at most {max}, and somebody has to be left to test. Still name the closest agent on the item, in case they go without, and pick one who's on the team anyway. Leave \"missing\" empty when the agents there can do it all.\n\nReply with only this JSON:\n{{\"items\": [{{\"text\": \"...\", \"test\": \"...\", \"by_reading\": false, \"judge\": false, \"early\": false, \"stage\": 1, \"builder\": \"@handle\", \"tester\": \"@handle\", \"after\": [1]}}], \"stages\": [{{\"proves\": \"...\"}}], \"needs\": [{{\"agent\": \"@handle\", \"items\": [1], \"programs\": [\"node\"], \"browser\": false, \"pages\": [{{\"url\": \"https://...\", \"signed_in\": false}}], \"commands\": [\"...\"]}}], \"team\": [{{\"agent\": \"@handle\", \"job\": \"what they do here, in under 10 words\", \"builds\": true, \"tests\": false}}], \"yours\": [{{\"title\": \"...\", \"why\": \"...\", \"kind\": \"do\" or \"give\" or \"look\", \"tell\": \"for look: what they should tell you\", \"steps\": [\"...\"], \"minutes\": 10, \"holds_up\": [2]}}], \"files\": [{{\"name\": \"...\", \"for\": \"...\"}}], \"missing\": [{MISSING}]}}",
            goal = crate::guard::quote(&p.goal),
            known = p.known(),
            given = p.given_list(),
            max = TEAM_MAX - 1,
            six = TEAM_MAX,
            who = if who.is_empty() { "(nobody yet)".to_string() } else { who.join("\n") },
            items = ITEMS_MAX,
            first = crate::project_stages::FIRST_MAX,
            more = crate::project_stages::STAGE_MAX,
            work = if p.own_folder { "this folder, where it belongs".to_string() } else { "the work/ folder".to_string() },
        );
        self.chief_job(i, JobKind::Plan, prompt);
    }

    fn take_project_plan(&mut self, i: usize, v: &Value) -> Result<(), String> {
        let chief = self.projects.list[i].chief;
        let mode = self.projects.list[i].mode;
        let mut items: Vec<Item> = Vec::new();
        for (k, x) in v["items"].as_array().ok_or("The plan has no list of what must be true.")?.iter().take(ITEMS_MAX).enumerate() {
            let n = k as u32 + 1;
            let text = text_of(x, "text", LINE_MAX);
            if text.is_empty() {
                continue;
            }
            items.push(Item {
                n,
                text,
                test: text_of(x, "test", TEST_MAX),
                by_reading: x["by_reading"].as_bool().unwrap_or(false),
                judge: x["judge"].as_bool().unwrap_or(false),
                early: x["early"].as_bool().unwrap_or(false),
                builder: self.agent_called(x["builder"].as_str().unwrap_or("")).unwrap_or(0),
                tester: self.agent_called(x["tester"].as_str().unwrap_or("")).unwrap_or(0),
                after: numbers_of(x, "after").into_iter().filter(|a| *a >= 1 && *a < n).collect(),
                ..Default::default()
            });
        }
        if items.is_empty() {
            return Err("The plan has nothing on its list.".into());
        }
        // the last line is always one full run
        let full = |t: &str| {
            let t = t.to_lowercase();
            t.contains("full run") || t.contains("start to finish") || t.contains("end to end") || t.contains("whole thing")
        };
        let n = items.iter().map(|x| x.n).max().unwrap_or(0) + 1;
        match items.last_mut().filter(|x| full(&x.text) && !x.judge) {
            Some(l) => {
                l.full = true;
                l.early = false;
            }
            None => items.push(Item { n, text: "One full run works from start to finish".into(), test: "Use the whole thing as its user would, from the first step to the last, with everything switched on.".into(), full: true, ..Default::default() }),
        }
        let mut stages = crate::project_stages::stages_of(v, &mut items);
        let wrong = crate::project_stages::faults(&items, &stages);
        if !wrong.is_empty() && self.projects.list[i].resent < crate::project_stages::RESEND {
            let p = &mut self.projects.list[i];
            p.resent += 1;
            p.items = items;
            self.write_plan(i, "", &wrong.iter().map(|w| format!("- {w}")).collect::<Vec<_>>().join("\n"));
            return Ok(());
        }
        if !wrong.is_empty() {
            crate::project_stages::split(&mut items, &mut stages);
        }
        let last = stages.len() as u32;
        items.iter_mut().filter(|x| x.full).for_each(|x| x.stage = last);
        // one early look: the first one marked, else the first piece when
        // there are stages, else about a third in
        let piece = if last > 1 { items.iter().rposition(|x| x.stage == 1) } else { None };
        let mark = items.iter().position(|x| x.early).or(piece).unwrap_or((items.len() / 3).min(items.len().saturating_sub(2)));
        for (k, x) in items.iter_mut().enumerate() {
            x.early = k == mark && !x.full;
        }
        let kept: Vec<Member> = self.projects.list[i].team.iter().filter(|m| m.mine).cloned().collect();
        let mut team: Vec<Member> = Vec::new();
        for x in v["team"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
            let Some(agent) = self.agent_called(x["agent"].as_str().unwrap_or("")) else { continue };
            if agent == chief || team.iter().any(|m| m.agent == agent) || (mode == Mode::Mine && !kept.iter().any(|m| m.agent == agent)) {
                continue;
            }
            team.push(Member { agent, job: text_of(x, "job", 90), builds: x["builds"].as_bool().unwrap_or(false), tests: x["tests"].as_bool().unwrap_or(false), mine: kept.iter().any(|m| m.agent == agent) });
        }
        // the ones it named for a line but forgot on the team
        for it in &items {
            for (a, builds) in [(it.builder, true), (it.tester, false)] {
                if a == 0 || a == chief || (mode == Mode::Mine && !kept.iter().any(|m| m.agent == a)) {
                    continue;
                }
                match team.iter_mut().find(|m| m.agent == a) {
                    Some(m) => {
                        m.builds |= builds;
                        m.tests |= !builds;
                    }
                    None => team.push(Member { agent: a, job: String::new(), builds, tests: !builds, mine: kept.iter().any(|m| m.agent == a) }),
                }
            }
        }
        // the person's own picks always stay
        for m in kept {
            if !team.iter().any(|t| t.agent == m.agent) {
                team.insert(0, Member { job: if m.job.is_empty() { "Stands by in case someone gets stuck".into() } else { m.job.clone() }, ..m });
            }
        }
        team.sort_by_key(|m| !m.mine);
        for m in &mut team {
            if m.job.trim().is_empty() {
                m.job = match (m.builds, m.tests) {
                    (true, true) => "Builds, and tests what others built",
                    (true, false) => "Builds",
                    (false, true) => "Tests, and builds nothing",
                    _ => "Stands by in case someone gets stuck",
                }
                .into();
            }
        }
        let wants = crate::project_try::wants_of(v, &items, |h| self.agent_called(h));
        let wrote = self.engine_of(chief);
        let p = &mut self.projects.list[i];
        p.items = items;
        p.stages = stages;
        p.stage = 1;
        p.wants = wants;
        p.wrote = wrote;
        p.team = team;
        p.yours = v["yours"].as_array().map(|a| a.iter().filter_map(yours_of).take(8).collect()).unwrap_or_default();
        p.settle_team();
        // a place on the team is for someone with something to do
        p.drop_idle();
        while p.over_by(0) > 0 {
            match p.leavers(&[]).into_iter().find(|l| l.2) {
                Some((m, ..)) => p.team.retain(|x| x.agent != m.agent),
                None => p.team.truncate(TEAM_MAX - 1),
            }
            p.settle_team();
        }
        p.hires.clear();
        p.state = State::Plan;
        self.add_hires(i, hires_of(v));
        Ok(())
    }

    fn take_files(&mut self, i: usize, v: &Value) {
        for x in v["files"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
            let (name, what) = (text_of(x, "name", 200), text_of(x, "for", 160));
            let last = |s: &str| s.trim_end_matches('/').rsplit('/').next().unwrap_or("").to_lowercase();
            if what.is_empty() {
                continue;
            }
            if let Some(f) = self.projects.list[i].inputs.iter_mut().find(|f| last(&f.name) == last(&name) || f.from == name || last(&f.copy) == last(&name)) {
                f.used_for = what;
            }
        }
    }

    /// What the rest is likely to cost: dollars, tokens with no known price.
    pub fn project_guess(&self, p: &Project) -> (f64, u64) {
        self.guess_for(p.items.iter().filter(|i| !matches!(i.st, St::Proven | St::LeftOut)))
    }
    fn guess_for<'a>(&self, items: impl Iterator<Item = &'a Item>) -> (f64, u64) {
        let mut sum = (0.0, 0);
        for i in items {
            let build = !i.full && !matches!(i.st, St::Built | St::Recheck);
            for a in [(build, i.builder), (!i.judge, i.tester)].into_iter().filter(|x| x.0 && x.1 != 0).map(|x| x.1) {
                let g = self.guess_task(a, "", false);
                if self.price_known(a, "") {
                    sum.0 += g.0;
                } else {
                    sum.1 += g.1;
                }
            }
        }
        sum
    }
    pub fn change_cost(&self, p: &Project, c: &Change) -> (f64, u64) {
        let mut q = p.clone();
        q.apply(c);
        let (a, b) = (self.project_guess(&q), self.project_guess(p));
        ((a.0 - b.0).max(0.0), a.1.saturating_sub(b.1))
    }

    /// The person approved the plan, with everything it needs in reach.
    pub fn approve_project(&mut self, id: u64) -> Result<(), String> {
        self.approve(id, false)
    }
    /// They approved it knowing what can't be reached.
    pub fn approve_anyway(&mut self, id: u64) -> Result<(), String> {
        self.approve(id, true)
    }
    fn approve(&mut self, id: u64, anyway: bool) -> Result<(), String> {
        let i = self.pi(id).ok_or("That project is gone.")?;
        if self.projects.list[i].state == State::Plan && !self.projects.demo {
            // the team may have changed a moment ago
            self.tick_tries(i, crate::mail::now_secs());
        }
        let p = &mut self.projects.list[i];
        if p.state != State::Plan {
            return Err("The plan isn't ready yet.".into());
        }
        p.items.retain(|x| x.full || !x.text.trim().is_empty());
        let there: Vec<u32> = p.items.iter().map(|x| x.n).collect();
        for x in &mut p.items {
            x.after.retain(|a| there.contains(a));
        }
        if p.items.iter().filter(|x| !x.full).count() == 0 {
            return Err("There's nothing on the list yet.".into());
        }
        p.settle_team();
        if let Some((_, why)) = p.gaps().into_iter().find(|g| g.0) {
            return Err(why);
        }
        if let Some(h) = p.hires.first() {
            return Err(format!("Nobody here can {}. Choose under Team what to do about it.", h.skill));
        }
        if p.trying() {
            return Err("Rookery is still trying what they need. Wait a moment, or skip what's left under Tools.".into());
        }
        if p.commands_open() {
            return Err("Choose under Tools whether they may run commands.".into());
        }
        let unmet: Vec<(u64, String)> = p.unmet().map(|t| (t.agent, format!("{}: {}. {}", t.need.words(), t.found.words().to_lowercase(), t.why))).collect();
        if !unmet.is_empty() && !anyway {
            return Err("Something they need isn't there yet. Look under Tools, or approve anyway.".into());
        }
        p.tidy_stages();
        p.make_folder()?;
        p.keep_before()?;
        self.stop_tries(i);
        let unmet: Vec<String> = unmet.into_iter().map(|(a, w)| if a == 0 { w } else { format!("{}: {w}", self.name_of(a)) }).collect();
        let p = &mut self.projects.list[i];
        if !p.stages.is_empty() {
            p.stage = 1;
        }
        p.state = State::Running;
        p.started = crate::mail::now_secs();
        let n = p.counted();
        let may = match p.commands_said {
            Some(true) => ", with commands in this folder",
            Some(false) => ", without commands",
            None => "",
        };
        p.history.push((p.started, format!("the plan: {n} things to prove, up to ${:.0}{may}", p.max_usd)));
        if !unmet.is_empty() {
            p.history.push((p.started, format!("starting without: {}", unmet.join("; "))));
            p.decided.push(format!("They approved the plan knowing that this wasn't in reach then: {}", unmet.join("; ")));
        }
        p.log("Everyone knows their part. I'll write here when something is proven, and ask you when I need you.");
        for y in p.yours.clone() {
            let wish = y.wish.clone();
            let items = y.items.iter().copied().filter(|n| there.contains(n)).collect();
            self.new_ask(i, Ask { id: 0, kind: AskKind::Do, title: y.title, why: y.why, steps: y.steps, minutes: y.minutes, items, hold: false, at: 0, agent: 0, answer: None, beside: false, wish });
        }
        self.papers(i);
        Ok(())
    }

    /// The person wants the plan changed before saying yes.
    pub fn replan(&mut self, id: u64, remarks: &str) {
        let Some(i) = self.pi(id) else { return };
        if self.projects.list[i].state == State::Plan && !remarks.trim().is_empty() {
            let at = crate::mail::now_secs();
            let (clean, _) = crate::guard::scrub(remarks.trim());
            self.projects.list[i].talk.push(Line { who: 0, at, text: clean.clone() });
            self.projects.list[i].heard = self.projects.list[i].talk.len();
            self.projects.list[i].resent = 0;
            self.write_plan(i, &clean, "");
        }
    }

    /// Try the chief's last job again after trouble.
    pub fn project_retry(&mut self, id: u64) {
        let Some(i) = self.pi(id) else { return };
        self.projects.list[i].trouble = None;
        match self.projects.list[i].state {
            State::Reading => self.ask_questions(i),
            State::Planning => {
                // a new plan is still owed what they asked to change
                let said = self.projects.list[i].talk.iter().rev().find(|l| l.who == 0).map(|l| l.text.clone()).unwrap_or_default();
                self.write_plan(i, &said, "");
            }
            State::Reporting => self.ask_report(i),
            _ => {
                // the talk picks up by itself: it's still unheard
            }
        }
    }

    pub(crate) fn papers(&mut self, i: usize) {
        let names: std::collections::HashMap<u64, String> = self.agents.iter().map(|a| (a.id, a.name.clone())).collect();
        let name_of = move |id: u64| names.get(&id).cloned().unwrap_or_else(|| "someone who left".into());
        let p = &self.projects.list[i];
        p.write_plan(&name_of);
        p.write_needs();
    }

    // ---------------------------------------------------------- asks

    pub(crate) fn new_ask(&mut self, i: usize, mut a: Ask) {
        self.seed_counter += 1;
        a.id = self.seed_counter;
        a.at = crate::mail::now_secs();
        let (name, title) = (self.projects.list[i].name.clone(), a.title.clone());
        self.projects.list[i].asks.push(a);
        self.projects.list[i].write_needs();
        let chief = self.projects.list[i].chief;
        let who = self.agents.iter().position(|x| x.id == chief);
        self.project_notice(i, who, format!("{name} needs you"), &title);
    }

    /// The person answered. `words` is what they typed, if anything.
    pub fn answer_ask(&mut self, id: u64, ask: u64, reply: Reply, words: &str) -> Result<(), String> {
        let i = self.pi(id).ok_or("That project is gone.")?;
        let mut words = words.trim().to_string();
        let Some(a) = self.projects.list[i].asks.iter().find(|a| a.id == ask && a.answer.is_none()).cloned() else { return Ok(()) };
        // a key goes in a file that code can read, never into the messages
        if crate::guard::has_secret(&words) {
            let p = &self.projects.list[i];
            keep_key(&p.folder, &a.title, &words)?;
            words = format!("The key is in {} in the project's folder. Let the code read it from there, and never print it.", crate::project_files::KEYS);
        }
        let p = &mut self.projects.list[i];
        let first = a.items.first().copied();
        let mut said = String::new();
        // something may be different now, so the same test may tell more
        for n in &a.items {
            if let Some(x) = p.item_mut(*n) {
                x.failed = false;
            }
        }
        match (&a.kind, &reply) {
            (AskKind::Allow { grant, detail, .. }, Reply::AllowOnce | Reply::AllowAll) => {
                if reply == Reply::AllowAll {
                    p.commands = true;
                    p.commands_said = Some(true);
                    p.history.push((crate::mail::now_secs(), "commands in this project's folder, without asking each time".into()));
                    said = "Allowed, and commands in this project no longer ask".into();
                } else {
                    said = "Allowed once".into();
                }
                let (g, d) = (grant.clone(), detail.clone());
                if let Some(x) = first.and_then(|n| p.item_mut(n)) {
                    x.grants.push(g);
                    // asked beside the work: it's there for the next step
                    if !a.beside && x.st != St::Built && x.st != St::Recheck {
                        x.st = St::Fix;
                        x.problems = vec![format!("The person now allows: {d}. Carry on from where you were.")];
                    }
                }
            }
            (AskKind::Allow { detail, .. }, _) => {
                said = "Not allowed".into();
                p.decided.push(format!("They don't allow this: {}. Find another way.{}", crate::truncate(detail, 200), after(&words)));
                if let Some(x) = first.and_then(|n| p.item_mut(n)).filter(|x| x.st == St::Todo && !a.beside) {
                    x.st = St::Fix;
                    x.problems = vec!["The person didn't allow a step you wanted to take. Do it another way.".into()];
                }
            }
            (AskKind::Judge, Reply::Yes) => {
                said = "It's right".into();
                if let Some(n) = first {
                    let prints = p.prints_for(n, &[]);
                    let at = crate::mail::now_secs();
                    let check = Check { did: "You looked at it yourself.".into(), saw: if words.is_empty() { "You said it's right.".into() } else { words.clone() }, ..Default::default() };
                    if let Some(x) = p.item_mut(n) {
                        x.st = St::Proven;
                        x.tries = 0;
                        x.problems.clear();
                        x.proof = Some(Proof { by: 0, at, checks: vec![check], prints, ..Default::default() });
                    }
                }
            }
            (AskKind::Judge, _) => {
                if words.is_empty() {
                    return Err("Say in a few words what should be different.".into());
                }
                said = "Not yet".into();
                if let Some(x) = first.and_then(|n| p.item_mut(n)) {
                    x.st = St::Fix;
                    x.problems = vec![format!("The person looked at it and said: {words}")];
                }
            }
            (AskKind::Stuck, Reply::LeaveOut) => {
                said = "Left out".into();
                if let Some(x) = first.and_then(|n| p.item_mut(n)) {
                    x.st = St::LeftOut;
                }
            }
            (AskKind::Stuck, r) => {
                let to = if let Reply::GiveTo(to) = r { Some(*to) } else { None };
                said = if to.is_some() { "Someone else tries".into() } else { "Another try".into() };
                if let Some(x) = first.and_then(|n| p.item_mut(n)) {
                    x.afresh();
                    if !words.is_empty() {
                        x.problems.push(format!("A hint from the person: {words}"));
                    }
                    if let Some(to) = to {
                        x.builder = to;
                    }
                    // a tick that keeps getting lost needs a test, not a fix
                    x.st = match x.st {
                        St::Todo => St::Todo,
                        St::Recheck if to.is_none() && words.is_empty() => St::Recheck,
                        _ => St::Fix,
                    };
                }
                if let Some(to) = to {
                    if let Some(m) = p.team.iter_mut().find(|m| m.agent == to) {
                        m.builds = true;
                    }
                }
                p.settle_team();
            }
            (AskKind::Do, Reply::Couldnt) => {
                said = COULDNT.into();
                let title = a.title.trim_end_matches('.');
                p.decided.push(format!("They couldn't do this: {title}.{} Find another way, and don't ask for it again.", after(&words)));
                for n in &a.items {
                    if let Some(x) = p.item_mut(*n).filter(|x| !a.beside && !matches!(x.st, St::Proven | St::LeftOut)) {
                        x.with_chief = true;
                    }
                }
            }
            (AskKind::Do, _) if matches!(a.wish, Wish::Look(_)) => {
                if words.is_empty() {
                    return Err("Write what you saw, add a picture or file, or press \u{201c}I couldn't\u{201d}.".into());
                }
                said = "Told".into();
                p.decided.push(format!("They were asked: {}. They saw: {words}", a.title.trim_end_matches('.')));
            }
            (AskKind::Do, _) => {
                said = "Done".into();
                let title = a.title.trim_end_matches('.');
                p.decided.push(if words.is_empty() { format!("They pressed Done on \u{201c}{title}\u{201d}, and gave no result. If you need one, look for it, and don't ask for the same thing again.") } else { format!("They did this: {title}.{}", after(&words)) });
            }
            (AskKind::Decide, _) => {
                if words.is_empty() {
                    return Err("Write your answer first.".into());
                }
                p.decided.push(format!("{} They said: {words}", a.title));
            }
            (AskKind::Look | AskKind::CheckIn, _) => said = "Carry on".into(),
            (AskKind::Stage(n), _) => {
                said = "Go on".into();
                if let Some(s) = p.stages.get_mut((*n as usize).wrapping_sub(1)) {
                    s.without = true;
                }
            }
            (AskKind::NoCommands, Reply::AllowAll) => {
                self.choose_commands(id, true);
                return Ok(());
            }
            (AskKind::NoCommands, Reply::LeaveOut) => {
                said = "Left out".into();
                for n in &a.items {
                    if let Some(x) = p.item_mut(*n) {
                        x.st = St::LeftOut;
                    }
                }
            }
            (AskKind::NoCommands, _) => {
                if words.is_empty() {
                    return Err("Say how it could be done without commands.".into());
                }
                for n in &a.items {
                    if let Some(x) = p.item_mut(*n) {
                        x.afresh();
                        x.problems.push(format!("It has to work without commands. A hint from the person: {words}"));
                        x.st = if x.st == St::Todo { St::Todo } else { St::Fix };
                    }
                }
            }
        }
        if !words.is_empty() {
            said = if said.is_empty() { words.clone() } else { format!("{said}. {words}") };
        }
        if let Some(x) = p.asks.iter_mut().find(|x| x.id == ask) {
            x.answer = Some(said);
        }
        if a.kind == AskKind::Look {
            p.looked = true;
        }
        self.papers(i);
        if reply == Reply::Couldnt && a.kind == AskKind::Do {
            self.project_say(id, &format!("I couldn't do \u{201c}{}\u{201d}.{}", a.title.trim_end_matches('.'), if words.is_empty() { String::new() } else { format!(" {words}") }));
        }
        // words said while looking at it are something for the chief
        if matches!(a.kind, AskKind::Look | AskKind::CheckIn) && !words.is_empty() {
            self.project_say(id, &words);
        }
        Ok(())
    }

    // ---------------------------------------------------------- a missing skill

    /// Skills nobody has, for the person to decide on. Returns how many are new.
    fn add_hires(&mut self, i: usize, list: Vec<Hire>) -> usize {
        let mut n = 0;
        for mut h in list {
            let p = &mut self.projects.list[i];
            h.items.retain(|n| p.item(*n).is_some_and(|x| !matches!(x.st, St::Proven | St::LeftOut)));
            // two lines need the same skill: it's one question
            // and so is one agent drafted twice under the same name
            if let Some(old) = p.hires.iter_mut().find(|o| o.skill.eq_ignore_ascii_case(&h.skill) || (!h.name.is_empty() && o.name.eq_ignore_ascii_case(&h.name))) {
                if !old.skill.eq_ignore_ascii_case(&h.skill) {
                    old.skill = format!("{} and {}", old.skill, h.skill);
                    old.told = format!("{}\n\n{}", old.told, h.told).trim().to_string();
                    old.builds |= h.builds;
                    old.tests |= h.tests;
                }
                old.items.extend(h.items.into_iter().filter(|n| !old.items.contains(n)).collect::<Vec<_>>());
                continue;
            }
            self.seed_counter += 1;
            h.id = self.seed_counter;
            self.projects.list[i].hires.push(h);
            n += 1;
        }
        n
    }

    /// Tell the person someone is missing, once the work is under way.
    fn hire_notice(&mut self, i: usize) {
        let p = &self.projects.list[i];
        let Some(h) = p.hires.last() else { return };
        let (name, chief, words) = (p.name.clone(), p.chief, format!("{} wants a new agent{}, because nobody here can {}. You decide.", self.name_of(p.chief), if h.name.is_empty() { String::new() } else { format!(", {}", h.name) }, h.skill));
        let who = self.agents.iter().position(|a| a.id == chief);
        self.project_notice(i, who, format!("{name} needs you"), &words);
    }

    /// The person's one yes to several things at once: these drafts are made,
    /// and `out` steps aside for them. Either all of it happens or none.
    pub fn create_hires(&mut self, id: u64, make: &[(u64, String, String, String)], out: &[u64]) -> Result<(), String> {
        let i = self.pi(id).ok_or("That project is gone.")?;
        let p = &self.projects.list[i];
        // pressed twice, or settled meanwhile: nothing is left to do
        let make: Vec<_> = make.iter().filter(|m| p.hires.iter().any(|h| h.id == m.0)).collect();
        if make.is_empty() {
            return Ok(());
        }
        if make.iter().any(|m| m.1.trim().is_empty() || m.2.trim().is_empty()) {
            return Err("Give it a name and say what it does.".into());
        }
        let joining: Vec<Hire> = p.hires.iter().filter(|h| make.iter().any(|m| m.0 == h.id)).cloned().collect();
        if p.over_by(joining.len()) > out.len() {
            return Err("The team is full. Pick who steps aside first.".into());
        }
        if !out.is_empty() && !p.can_leave(&joining, out) {
            return Err("They can't step aside right now: somebody has to be left to build and to test. Pick someone else.".into());
        }
        if !out.is_empty() {
            let left = crate::mail::names_list(&out.iter().map(|a| self.name_of(*a)).collect::<Vec<_>>());
            let new = crate::mail::names_list(&make.iter().map(|m| m.1.trim().to_string()).collect::<Vec<_>>());
            let p = &mut self.projects.list[i];
            p.team.retain(|m| !out.contains(&m.agent));
            p.settle_team();
            p.history.push((crate::mail::now_secs(), format!("{left} stepped aside for {new}")));
            if p.state.started() {
                p.log(format!("{left} stepped aside for {new}."));
            }
        }
        for (hire, name, job, told) in make {
            self.answer_hire(id, *hire, Fill::Create { name: name.clone(), job: job.clone(), told: told.clone() })?;
        }
        Ok(())
    }

    /// The person decided about a missing skill. Only this makes an agent.
    pub fn answer_hire(&mut self, id: u64, hire: u64, what: Fill) -> Result<(), String> {
        let i = self.pi(id).ok_or("That project is gone.")?;
        let Some(h) = self.projects.list[i].hires.iter().find(|h| h.id == hire).cloned() else { return Ok(()) };
        let p = &self.projects.list[i];
        let full = p.team.len() + 1 >= TEAM_MAX;
        let no_room = || Err("The team is full. Pick who steps aside first, or use someone who's on it.".to_string());
        let said = match what {
            Fill::Create { name, job, told } => {
                if full {
                    return no_room();
                }
                if name.trim().is_empty() || job.trim().is_empty() {
                    return Err("Give it a name and say what it does.".into());
                }
                let h = Hire { job: job.trim().to_string(), ..h.clone() };
                let agent = crate::creator::make_hire(self, name.trim(), &h.job, told.trim());
                self.projects.list[i].fill(&h, agent);
                format!("{} is new, because nobody here could {}", self.name_of(agent), h.skill)
            }
            Fill::Use(agent) => {
                if agent == p.chief || self.agent_by_id(agent).is_none_or(|a| a.archived || !a.provider.is_real()) {
                    return Err("Pick an agent on a real engine who doesn't lead the project.".into());
                }
                if full && p.member(agent).is_none() {
                    return no_room();
                }
                self.projects.list[i].fill(&h, agent);
                format!("{} does what needs someone who can {}", self.name_of(agent), h.skill)
            }
            Fill::Without => {
                let p = &mut self.projects.list[i];
                p.items.iter_mut().filter(|x| h.items.contains(&x.n)).for_each(|x| x.without = true);
                p.decided.push(format!("They chose to go on without someone who can {}. Do the best you can with who's there, and say plainly what's weaker for it.", h.skill));
                format!("going on without someone who can {}", h.skill)
            }
        };
        let p = &mut self.projects.list[i];
        p.hires.retain(|x| x.id != hire);
        p.history.push((crate::mail::now_secs(), said.clone()));
        if p.state.started() {
            p.log(format!("All right: {said}."));
        }
        self.papers(i);
        Ok(())
    }

    // ---------------------------------------------------------- the talk

    pub fn project_say(&mut self, id: u64, text: &str) {
        let Some(i) = self.pi(id) else { return };
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        if self.projects.list[i].state == State::Plan {
            self.replan(id, text);
            return;
        }
        let at = crate::mail::now_secs();
        let (clean, _) = crate::guard::scrub(text);
        self.projects.list[i].talk.push(Line { who: 0, at, text: clean });
    }

    /// Add files, a folder or a link to a project that has its folder.
    pub fn project_give(&mut self, id: u64, given: Vec<Input>) -> Result<(), String> {
        let i = self.pi(id).ok_or("That project is gone.")?;
        let p = &mut self.projects.list[i];
        let new: Vec<Input> = given.into_iter().filter(|g| !p.inputs.iter().any(|x| x.from == g.from)).collect();
        if new.is_empty() {
            return Err("That's already in the project.".into());
        }
        let names: Vec<String> = new.iter().map(|n| n.name.clone()).collect();
        p.inputs.extend(new);
        let held = p.bring_in()?;
        if !held.is_empty() {
            p.log(format!("I left out {}: it looks like a key or password.", crate::mail::names_list(&held.iter().take(4).cloned().collect::<Vec<_>>())));
        }
        if p.state.started() || p.state == State::Plan {
            // the chief says what it's for, and whether the plan has to change
            let at = crate::mail::now_secs();
            p.talk.push(Line { who: 0, at, text: format!("I added {}. What is it for, and does it change the plan?", crate::mail::names_list(&names)) });
        }
        self.papers(i);
        Ok(())
    }

    /// A notice that opens the project when it's clicked.
    fn project_notice(&mut self, i: usize, who: Option<usize>, title: String, words: &str) {
        let id = self.projects.list[i].id;
        self.notice_to(crate::notify::Kind::Approval, who, Some(crate::notify::Target::Project(id)), title, words);
    }

    /// Take back something the person gave. Only Rookery's copy goes.
    pub fn project_take_back(&mut self, id: u64, k: usize) {
        let Some(i) = self.pi(id) else { return };
        let p = &mut self.projects.list[i];
        let Some(name) = p.inputs.get(k).map(|x| x.name.clone()) else { return };
        p.take_out(k);
        if p.state.started() {
            p.log(format!("You took back {name}. The team won't use it any more."));
        }
        self.papers(i);
    }

    /// A new goal before the plan is approved: the chief starts over.
    pub fn project_goal(&mut self, id: u64, goal: &str) {
        let Some(i) = self.pi(id) else { return };
        if self.projects.list[i].state.started() || goal.trim().is_empty() {
            return;
        }
        if let Some(j) = self.projects.list[i].chief_job.take() {
            self.stop_job(j.agent, j.qid);
            self.settle_job(i, &j);
        }
        let p = &mut self.projects.list[i];
        p.goal = goal.trim().to_string();
        p.questions.clear();
        p.items.clear();
        p.stages.clear();
        p.wants.clear();
        p.yours.clear();
        p.hires.clear();
        p.resent = 0;
        p.team.retain(|m| m.mine);
        self.stop_tries(i);
        self.projects.list[i].trials.clear();
        self.ask_questions(i);
    }

    /// "Look only" and "May change" on a folder the person added.
    pub fn project_folder_mode(&mut self, id: u64, k: usize) -> Result<(), String> {
        let i = self.pi(id).ok_or("That project is gone.")?;
        let started = self.projects.list[i].state.started();
        let p = &mut self.projects.list[i];
        let Some(x) = p.inputs.get_mut(k).filter(|x| x.kind == InputKind::Folder) else { return Ok(()) };
        if x.may_change {
            x.may_change = false;
            return Ok(());
        }
        if let Some(why) = crate::project_files::folder_problem(&PathBuf::from(&x.from)) {
            return Err(why);
        }
        x.may_change = true;
        if started {
            if let Err(e) = p.keep_before() {
                p.inputs[k].may_change = false;
                return Err(e);
            }
        }
        Ok(())
    }

    fn digest(&self, i: usize) -> String {
        let p = &self.projects.list[i];
        let rows: Vec<String> = p
            .items
            .iter()
            .map(|x| {
                let mut r = format!("{}. {}{} [{}; built by {}, tested by {}]", x.n, if p.staged() { format!("(stage {}) ", x.stage) } else { String::new() }, x.text, p.shown(x).words(), self.handle_of(x.builder), if x.judge { "the person".into() } else { self.handle_of(x.tester) });
                if !x.problems.is_empty() && x.st != St::Proven {
                    r.push_str(&format!(" Wrong now: {}", crate::truncate(&x.problems.join("; "), 600)));
                    if let Some(s) = x.saw.last() {
                        r.push_str(&format!(" {}", crate::truncate(s, 300)));
                    }
                }
                r
            })
            .collect();
        let asks: Vec<String> = p.open_asks().map(|a| format!("- {}", a.title)).chain(p.hires.iter().map(|h| format!("- who should {}, because nobody here can", h.skill))).collect();
        let team: Vec<String> = p.team.iter().map(|m| format!("- {} {}: {}", self.handle_of(m.agent), self.name_of(m.agent), m.job)).collect();
        let others: Vec<String> = self.agents.iter().filter(|a| !a.archived && a.provider.is_real() && a.id != p.chief && p.member(a.id).is_none()).take(12).map(|a| format!("- @{} {}: {}", a.handle.trim_start_matches('@'), a.name, crate::truncate(&a.role, 80))).collect();
        format!(
            "The goal:\n{}\n{}\n{}\n\nThe list:\n{}\n{}\n\nThe team:\n{}\n\nNot on the team:\n{}\n\nWaiting for the person:\n{}\n\nSpent: {} of ${:.2}.{}",
            crate::guard::quote(&p.goal),
            p.known(),
            p.given_list(),
            rows.join("\n"),
            if p.staged() && p.state.started() { format!("\nWhat runs now is {}. Nothing of a later stage starts before it's proven, unless the person says so.", p.stage_words()) } else { String::new() },
            team.join("\n"),
            if others.is_empty() { "nobody".into() } else { others.join("\n") },
            if asks.is_empty() { "nothing".into() } else { asks.join("\n") },
            crate::spend::money(self.project_spent(p).0),
            p.max_usd,
            if p.state == State::Paused { " It's paused." } else { "" }
        )
    }

    fn talk_now(&mut self, i: usize) {
        let p = &self.projects.list[i];
        let from = p.heard.min(p.talk.len());
        let new: Vec<String> = p.talk[from..].iter().filter(|l| l.who == 0).map(|l| l.text.clone()).collect();
        if new.is_empty() {
            return;
        }
        let before: Vec<String> = p.talk[..from].iter().rev().take(8).rev().map(|l| format!("{}: {}", if l.who == 0 { "The person" } else { "You" }, crate::truncate(&l.text, 300))).collect();
        let learned = learned_part(p);
        let prompt = format!(
            "{RULES}\n\nYou are the chief of staff for this project. You answer the person, and you never change a file yourself.\n\n{}\n{learned}\nThe talk so far:\n{}\n\nWhat the person says now:\n{}\n\nAnswer in a few plain sentences. If you need to know something, look in the folder.\nIf what they say changes what has to be true, who's on the team or how much it may spend, don't just agree: put it in \"change\", and they'll see what it does and say yes or no. If nothing has to change, leave \"change\" null.\nYour words start no work. When something on the list doesn't work, or the person wants it fixed, put it in \"fix\": it goes back to its builder at once, with what you write in \"what\". When the person couldn't do what they were asked, find another way: change the line or its test in \"change\", or say in \"fix\" what the agent does instead. Never ask for the same again. Never say that an agent will do something unless it's in \"fix\" or \"change\"; if you put it in neither, say that nothing starts by itself. Before you ask the person to look something up or do it, read what the testers wrote in proof/, and never ask them for work an agent here can do.\nIf it needs a skill that nobody listed above has, on the team or not, put it in \"missing\" with a draft of an agent who has it; the person decides. In its \"items\" use the item numbers, and for lines you add in this change \"new\": [1] for the first of them. A team is {six} at most, you included, and each agent you draft takes a place. There {left} now, and when it's full the person picks who steps aside. So draft as few as you can, and one agent for two skills when one could have both. Otherwise leave \"missing\" empty.\n{staged}\nReply with only this JSON:\n{{\"reply\": \"...\", \"change\": null or {{\"why\": \"...\", \"add\": [{{\"text\": \"...\", \"test\": \"what the tester does and must see\", \"by_reading\": false, \"judge\": false, \"builder\": \"@handle\", \"tester\": \"@handle\", \"after\": [1]{stage}}}], \"edit\": [{{\"n\": 3, \"text\": \"...\", \"test\": \"...\"}}], \"remove\": [4], \"agents\": [{{\"agent\": \"@handle\", \"job\": \"...\", \"builds\": true, \"tests\": false}}], \"limit\": null}}, \"fix\": [{{\"n\": 3, \"what\": \"what's wrong, and what it has to do\"}}], \"files\": [{{\"name\": \"...\", \"for\": \"...\"}}], \"missing\": [{MISSING}]}}",
            self.digest(i),
            if before.is_empty() { "(nothing yet)".into() } else { before.join("\n") },
            crate::guard::quote(&new.join("\n\n")),
            staged = if p.stages.is_empty() { String::new() } else { format!("The list goes in stages of {} new lines at most, and there are {} now. Give each line you add its \"stage\"; a number after the last one makes a new stage. One line is one thing.\n", crate::project_stages::STAGE_MAX, p.stages.len()) },
            stage = if p.stages.is_empty() { "" } else { ", \"stage\": 2" },
            six = TEAM_MAX,
            left = match TEAM_MAX.saturating_sub(p.team.len() + 1) {
                0 => "are no free places".to_string(),
                1 => "is 1 free place".into(),
                n => format!("are {n} free places"),
            },
        );
        self.chief_job(i, JobKind::Talk, prompt);
    }

    fn take_change(&self, i: usize, v: &Value) -> Option<Change> {
        let c = v.get("change").filter(|c| c.is_object())?;
        let p = &self.projects.list[i];
        let list = |k: &str| c[k].as_array().cloned().unwrap_or_default();
        let mut out = Change { why: text_of(c, "why", 400), ..Default::default() };
        let room = ITEMS_MAX.saturating_sub(p.counted());
        let mut said = Vec::new();
        for x in list("add").iter().take(room) {
            let text = text_of(x, "text", LINE_MAX);
            if text.is_empty() {
                continue;
            }
            said.push(x["stage"].as_u64().map(|s| s.min(99) as u32));
            out.add.push(Item {
                text,
                test: text_of(x, "test", TEST_MAX),
                by_reading: x["by_reading"].as_bool().unwrap_or(false),
                judge: x["judge"].as_bool().unwrap_or(false),
                builder: self.agent_called(x["builder"].as_str().unwrap_or("")).unwrap_or(0),
                tester: self.agent_called(x["tester"].as_str().unwrap_or("")).unwrap_or(0),
                after: numbers_of(x, "after").into_iter().filter(|a| p.item(*a).is_some_and(|x| !x.full)).collect(),
                ..Default::default()
            });
        }
        for x in list("edit") {
            let n = x["n"].as_u64().unwrap_or(0) as u32;
            let text = text_of(&x, "text", LINE_MAX);
            if let Some(old) = p.item(n) {
                if !text.is_empty() && (text != old.text || !text_of(&x, "test", TEST_MAX).is_empty()) {
                    out.edit.push((n, text, text_of(&x, "test", TEST_MAX)));
                }
            }
        }
        out.remove = numbers_of(c, "remove").into_iter().filter(|n| p.item(*n).is_some_and(|x| !x.full && x.st != St::LeftOut)).collect();
        crate::project_stages::place(p, &mut out, &said, &texts_of(c, "stages", 8));
        for x in list("agents") {
            let Some(agent) = self.agent_called(x["agent"].as_str().unwrap_or("")) else { continue };
            if agent != p.chief && p.member(agent).is_none() && p.team.len() + out.team.len() + 1 < TEAM_MAX {
                out.team.push(Member { agent, job: text_of(&x, "job", 90), builds: x["builds"].as_bool().unwrap_or(true), tests: x["tests"].as_bool().unwrap_or(false), mine: false });
            }
        }
        out.limit = c["limit"].as_f64().filter(|l| *l > 0.0 && (*l - p.max_usd).abs() > 0.005);
        let empty = out.add.is_empty() && out.edit.is_empty() && out.remove.is_empty() && out.team.is_empty() && out.limit.is_none();
        // the lines it adds are counted from 1 there, and from NEW here
        out.hires = hires_of(v);
        for (h, x) in out.hires.iter_mut().zip(v["missing"].as_array().into_iter().flatten().filter(|x| !text_of(x, "skill", 80).is_empty())) {
            h.items.extend(numbers_of(x, "new").into_iter().filter(|k| *k >= 1 && *k as usize <= out.add.len()).map(|k| NEW + k - 1));
        }
        (!empty).then_some(out)
    }

    /// The person's yes or no to a change of plan.
    pub fn answer_change(&mut self, id: u64, yes: bool) {
        let Some(i) = self.pi(id) else { return };
        let Some(c) = self.projects.list[i].change.take() else { return };
        if !yes {
            self.projects.list[i].log("All right, the plan stays as it was.");
            return;
        }
        // the line someone is on right now changes under them: stop it first
        let now: Option<Job> = self.projects.list[i].work_job.clone().filter(|j| matches!(j.kind, JobKind::Build(n) | JobKind::Test(n) if c.edit.iter().any(|e| e.0 == n) || c.remove.contains(&n)));
        if let Some(j) = now {
            self.stop_step(i, j);
        }
        let mut c = c;
        for h in &mut c.hires {
            self.seed_counter += 1;
            h.id = self.seed_counter;
        }
        let p = &mut self.projects.list[i];
        p.apply(&c);
        let at = crate::mail::now_secs();
        p.history.push((at, change_words(&c)));
        p.report = None;
        p.ended = 0;
        if matches!(p.state, State::Finished | State::Reporting) {
            p.state = State::Running;
            p.chief_job = p.chief_job.take().filter(|j| j.kind == JobKind::Talk);
        }
        if c.limit.is_some() && matches!(p.pause, Some(Pause::Money { .. })) {
            p.pause = None;
            p.state = State::Running;
        }
        p.log(format!("Changed the plan: {}.", change_words(&c)));
        self.papers(i);
    }

    // ---------------------------------------------------------- stop and go

    pub fn pause_project(&mut self, id: u64) {
        if let Some(p) = self.projects.get_mut(id).filter(|p| p.state == State::Running) {
            p.state = State::Paused;
            p.pause = Some(Pause::You);
        }
    }
    pub fn resume_project(&mut self, id: u64) {
        let Some(i) = self.pi(id) else { return };
        let p = &mut self.projects.list[i];
        if p.state == State::Paused {
            p.state = State::Running;
            p.pause = None;
            p.not_before = 0;
            p.settle_team();
        }
    }
    /// More money, and on it goes.
    pub fn project_limit(&mut self, id: u64, usd: f64) {
        let Some(i) = self.pi(id) else { return };
        let spent = self.project_spent(&self.projects.list[i]).0;
        let p = &mut self.projects.list[i];
        let was = p.max_usd;
        p.max_usd = usd.max(spent);
        if p.max_usd > was {
            p.history.push((crate::mail::now_secs(), format!("spending up to ${:.2}", p.max_usd)));
        }
        if matches!(p.pause, Some(Pause::Money { .. })) {
            self.resume_project(id);
        }
        self.papers(i);
    }
    /// More tokens, for agents with no known price.
    pub fn project_more_tokens(&mut self, id: u64) {
        let Some(i) = self.pi(id) else { return };
        self.projects.list[i].max_tokens += crate::nightshift::DEFAULT_MAX_TOKENS;
        self.resume_project(id);
    }
    /// Stop here: what isn't proven is left out, and the report says so.
    pub fn wrap_up_project(&mut self, id: u64) {
        let Some(i) = self.pi(id) else { return };
        if let Some(j) = self.projects.list[i].work_job.clone() {
            self.stop_step(i, j);
        }
        let p = &mut self.projects.list[i];
        for x in p.items.iter_mut().filter(|x| x.st != St::Proven) {
            x.st = St::LeftOut;
        }
        for a in p.asks.iter_mut().filter(|a| a.answer.is_none()) {
            a.answer = Some("Stopped before this was needed".into());
        }
        p.change = None;
        p.hires.clear();
        p.pause = None;
        self.ask_report(i);
    }

    /// Stop the step in hand right now. What it did so far stays.
    pub fn stop_step_now(&mut self, id: u64) {
        let Some(i) = self.pi(id) else { return };
        if let Some(j) = self.projects.list[i].work_job.clone() {
            self.stop_step(i, j);
            self.projects.list[i].log("Stopped that step. What it did so far is kept, and it starts again when you carry on.");
        }
    }
    pub(crate) fn stop_step(&mut self, i: usize, j: Job) {
        self.stop_job(j.agent, j.qid);
        // stop_job may have added the changes it made
        let j = self.projects.list[i].work_job.take().unwrap_or(j);
        self.settle_job(i, &j);
        let files = self.files_of(&j);
        if let JobKind::Build(n) | JobKind::Test(n) = j.kind {
            if let Some(x) = self.projects.list[i].item_mut(n) {
                x.st = match j.kind {
                    JobKind::Test(_) => St::Built,
                    _ if x.problems.is_empty() => St::Todo,
                    _ => St::Fix,
                };
                add_new(&mut x.files, files);
            }
            if x_full_or_judge_test(&self.projects.list[i], n, j.kind) {
                if let Some(x) = self.projects.list[i].item_mut(n) {
                    x.st = St::Todo;
                }
            }
        }
        self.recheck(i, None);
    }

    /// Take a project off the list. Its folder stays where it is.
    pub fn forget_project(&mut self, id: u64) {
        let Some(i) = self.pi(id) else { return };
        self.stop_tries(i);
        let jobs: Vec<Job> = self.projects.list[i].jobs().cloned().collect();
        for j in jobs {
            self.stop_job(j.agent, j.qid);
        }
        self.projects.list.remove(i);
        for a in &mut self.agents {
            a.room_sessions.remove(&id);
        }
    }

    pub fn save_team(&mut self, id: u64, name: &str) {
        let Some(p) = self.projects.get(id) else { return };
        let name = if name.trim().is_empty() { format!("{} team", p.name) } else { name.trim().to_string() };
        let members = p.team.iter().map(|m| Member { mine: true, ..m.clone() }).collect();
        self.projects.teams.retain(|t| t.name != name);
        self.projects.teams.push(SavedTeam { name: name.clone(), members });
        self.say(format!("Saved as \u{201c}{name}\u{201d}"));
    }

    // ---------------------------------------------------------- the clock

    /// What it has used, the step in hand included.
    pub fn project_spent(&self, p: &Project) -> (f64, u64) {
        p.jobs().map(|j| self.job_used(j.qid)).fold((p.spent(), p.tokens()), |(a, b), (c, d)| (a + c, b + d))
    }

    pub fn tick_projects(&mut self) {
        if self.projects.demo {
            return;
        }
        let now = crate::mail::now_secs();
        let gap = if self.projects.last_tick == 0 { 0 } else { now - self.projects.last_tick };
        self.projects.last_tick = now;
        self.collect_looks();
        self.note_waiting(now);
        let look = now - self.projects.last_look >= 20;
        if look {
            self.projects.last_look = now;
        }
        for i in 0..self.projects.list.len() {
            if gap > 300 && self.projects.list[i].state == State::Running {
                let t = crate::project_files::day_time;
                let note = format!("Your Mac slept from {} to {}. Nothing was lost, and the work carries on.", &t(now - gap)[11..], &t(now)[11..]);
                self.projects.list[i].log(note);
            }
            self.collect_chief(i);
            self.collect_work(i, now);
            // files the person (or anything else) changed between steps
            if look && self.projects.list[i].work_job.is_none() && self.projects.list[i].state.started() && !matches!(self.projects.list[i].state, State::Reporting) {
                self.recheck(i, None);
            }
            if self.projects.list[i].chief_job.is_none() && self.projects.list[i].trouble.is_none() && self.projects.list[i].state.started() {
                let p = &self.projects.list[i];
                if p.talk[p.heard.min(p.talk.len())..].iter().any(|l| l.who == 0) {
                    self.talk_now(i);
                }
            }
            match self.projects.list[i].state {
                State::Running => self.next(i, now),
                State::Plan => self.tick_tries(i, now),
                _ => {}
            }
        }
    }

    /// Something that keeps the Mac awake: work is due and nothing waits.
    pub fn projects_busy(&self) -> bool {
        self.projects.list.iter().any(|p| p.awake && (p.jobs().next().is_some() || (p.state == State::Running && p.next_step().is_some())))
    }

    /// A job's end: its cost goes on the project's books.
    fn settle_job(&mut self, i: usize, j: &Job) {
        let (usd, tokens) = self.job_used(j.qid);
        self.projects.list[i].add_used(j.agent, usd, tokens);
        if let JobKind::Build(n) | JobKind::Test(n) = j.kind {
            if let Some(x) = self.projects.list[i].item_mut(n) {
                x.usd += usd;
            }
        }
    }

    /// How a job ended, if it has.
    pub(crate) fn ended(&mut self, j: &Job) -> Option<JobOut> {
        let alive = self.job_alive(j.agent, j.qid);
        match self.flow_jobs.get(&j.qid) {
            Some(o) if o.done => self.flow_jobs.remove(&j.qid),
            Some(_) if alive => None,
            _ => {
                self.flow_jobs.remove(&j.qid);
                Some(JobOut { done: true, error: Some("the job was stopped".into()), ..Default::default() })
            }
        }
    }

    // ---------------------------------------------------------- the chief

    fn collect_chief(&mut self, i: usize) {
        let Some(j) = self.projects.list[i].chief_job.clone() else { return };
        let Some(out) = self.ended(&j) else { return };
        self.settle_job(i, &j);
        self.projects.list[i].chief_job = None;
        let chief = self.name_of(j.agent);
        if let Some(e) = &out.error {
            if j.kind == JobKind::Report {
                self.take_report(i, None);
            } else {
                self.projects.list[i].trouble = Some(format!("{chief} couldn't finish: {}", crate::truncate(e, 240)));
            }
            return;
        }
        let v = json_in(&out.text);
        if let Some(v) = &v {
            self.take_files(i, v);
        }
        match j.kind {
            JobKind::Questions => {
                let q: Vec<Question> = v
                    .as_ref()
                    .and_then(|v| v["questions"].as_array())
                    .map(|a| a.iter().map(|x| Question { text: text_of(x, "text", 200), options: texts_of(x, "options", 4), answer: String::new() }).filter(|q| !q.text.is_empty()).take(3).collect())
                    .unwrap_or_default();
                if q.is_empty() {
                    self.write_plan(i, "", "");
                } else {
                    let p = &mut self.projects.list[i];
                    p.questions = q;
                    p.state = State::Questions;
                }
            }
            JobKind::Plan => {
                let r = match &v {
                    Some(v) => self.take_project_plan(i, v),
                    None => Err("The plan didn't come back in a shape Rookery can read.".into()),
                };
                match r {
                    // it went back to the chief
                    Ok(()) if self.projects.list[i].state != State::Plan => {}
                    Ok(()) => {
                        self.papers(i);
                        let who = self.agents.iter().position(|a| a.id == j.agent);
                        let name = self.projects.list[i].name.clone();
                        self.project_notice(i, who, format!("The plan for {name} is ready"), "Nothing starts until you approve it.");
                    }
                    Err(e) => self.projects.list[i].trouble = Some(e),
                }
            }
            JobKind::Talk => {
                let reply = v.as_ref().map(|v| text_of(v, "reply", 3000)).filter(|r| !r.is_empty()).unwrap_or_else(|| words_in(&out.text));
                let change = v.as_ref().and_then(|v| self.take_change(i, v));
                let at = crate::mail::now_secs();
                self.seed_counter += 1;
                let cid = self.seed_counter;
                let p = &mut self.projects.list[i];
                let mut later = p.talk.split_off(j.heard.min(p.talk.len()));
                p.talk.push(Line { who: j.agent, at, text: if reply.is_empty() { "I've read it.".into() } else { reply } });
                p.heard = p.talk.len();
                p.talk.append(&mut later);
                // it had its turn: what waited for that goes on
                if self.projects.list[i].talk[self.projects.list[i].heard..].iter().all(|l| l.who != 0) {
                    self.projects.list[i].items.iter_mut().for_each(|x| x.with_chief = false);
                }
                self.send_lines_back(i, v.as_ref());
                let p = &mut self.projects.list[i];
                if let Some(c) = change {
                    p.change = Some(Change { id: cid, ..c });
                    let name = p.name.clone();
                    let who = self.agents.iter().position(|a| a.id == j.agent);
                    self.project_notice(i, who, format!("{name}: a change of plan"), "It waits for your yes.");
                } else if matches!(self.projects.list[i].state, State::Running | State::Paused) && self.add_hires(i, v.as_ref().map(hires_of).unwrap_or_default()) > 0 {
                    self.projects.list[i].write_needs();
                    self.hire_notice(i);
                }
            }
            JobKind::Report => self.take_report(i, v.as_ref()),
            _ => {}
        }
    }

    /// Lines the chief says have to be fixed go back to their builder now.
    fn send_lines_back(&mut self, i: usize, v: Option<&Value>) {
        let list: Vec<(u32, String)> = v.and_then(|v| v["fix"].as_array()).map(|a| a.iter().filter_map(|x| Some((x["n"].as_u64()? as u32, text_of(x, "what", 600)))).filter(|x| !x.1.is_empty()).take(6).collect()).unwrap_or_default();
        for (n, what) in list {
            let p = &self.projects.list[i];
            let Some(x) = p.item(n).filter(|x| x.st != St::LeftOut).cloned() else { continue };
            let name = crate::truncate(&x.text, 90);
            if !matches!(p.state, State::Running | State::Paused) {
                self.projects.list[i].log(format!("Nothing has started on \u{201c}{name}\u{201d}: the project isn't running. Ask for a change of plan to open it again."));
                continue;
            }
            // whoever is on it now is working from the old words
            if let Some(j) = p.work_job.clone().filter(|j| matches!(j.kind, JobKind::Build(k) | JobKind::Test(k) if k == n)) {
                self.stop_step(i, j);
            }
            let to = self.name_of(x.builder);
            let p = &mut self.projects.list[i];
            if let Some(x) = p.item_mut(n) {
                if x.st != St::Todo {
                    x.st = St::Fix;
                }
                x.problems.retain(|w| *w != what);
                x.problems.push(what);
            }
            let when = if p.asked_about(n) {
                " once you've answered what it's waiting for"
            } else if p.state == State::Paused {
                " when you carry on"
            } else {
                ""
            };
            p.log(format!("\u{201c}{name}\u{201d} goes back to {to}{when}."));
        }
    }

    fn ask_report(&mut self, i: usize) {
        self.projects.list[i].state = State::Reporting;
        for a in self.projects.list[i].asks.iter_mut().filter(|a| a.beside && a.answer.is_none()) {
            a.answer = Some("It was finished without it".into());
        }
        let p = &self.projects.list[i];
        let left: Vec<String> = p.items.iter().filter(|x| x.st == St::LeftOut).map(|x| format!("- {}", x.text)).collect();
        let prompt = format!(
            "{RULES}\n\nYou are the chief of staff for this project, and the work is over. Write the report for the person. You never change a file yourself.\n\n{}\n\nLeft out, so not done:\n{}\n\nSay what they have now, in one short paragraph, as things they can use. Then what's left for them alone to do, with exact steps (going live, real money, publishing, an account). Then be honest about what nobody has tested: things a careful person would ask about that weren't on the list. Don't claim anything the list doesn't show as proven.\n\nReply with only this JSON:\n{{\"have\": \"...\", \"left\": [{{\"title\": \"...\", \"why\": \"...\", \"steps\": [\"...\"], \"minutes\": 5}}], \"untested\": [\"...\"]}}",
            self.digest(i),
            if left.is_empty() { "nothing".into() } else { left.join("\n") }
        );
        self.chief_job(i, JobKind::Report, prompt);
    }

    fn take_report(&mut self, i: usize, v: Option<&Value>) {
        let at = crate::mail::now_secs();
        let p = &mut self.projects.list[i];
        // without the chief's words, the list itself is the report
        let have = v.map(|v| text_of(v, "have", 1500)).filter(|h| !h.is_empty()).unwrap_or_else(|| {
            let done: Vec<String> = p.items.iter().filter(|x| x.st == St::Proven).map(|x| x.text.trim_end_matches('.').to_string()).collect();
            if done.is_empty() { "Nothing was proven before it stopped.".into() } else { format!("{}.", done.join(". ")) }
        });
        let mut untested: Vec<String> = p.items.iter().filter(|x| x.st == St::LeftOut).map(|x| format!("{} (left out)", x.text.trim_end_matches('.'))).collect();
        untested.extend(v.map(|v| texts_of(v, "untested", 8)).unwrap_or_default());
        let left = v.and_then(|v| v["left"].as_array()).map(|a| a.iter().filter_map(yours_of).take(6).collect()).unwrap_or_default();
        p.report = Some(Report { have, untested, left, at });
        p.state = State::Finished;
        p.pause = None;
        p.ended = at;
        p.log("It's finished. Your report is ready.");
        self.papers(i);
        let names: std::collections::HashMap<u64, String> = self.agents.iter().map(|a| (a.id, a.name.clone())).collect();
        let p = &self.projects.list[i];
        p.write_report(&|id| names.get(&id).cloned().unwrap_or_else(|| "Someone who left".into()));
        let (name, chief, body) = (p.name.clone(), p.chief, format!("{}. The report is ready.", p.score()));
        let who = self.agents.iter().position(|a| a.id == chief);
        let id = self.projects.list[i].id;
        self.notice_to(crate::notify::Kind::Finished, who, Some(crate::notify::Target::Project(id)), format!("{name} is finished"), &body);
    }

    // ---------------------------------------------------------- the work

    fn next(&mut self, i: usize, now: i64) {
        if self.projects.list[i].work_job.is_some() || self.projects.list[i].not_before > now {
            return;
        }
        if self.projects.list[i].all_proven() {
            // the chief may be answering with a change of plan
            if self.projects.list[i].chief_job.is_some() {
                return;
            }
            // one last look at the files before saying so
            self.recheck(i, None);
            if self.projects.list[i].all_proven() {
                self.ask_report(i);
            }
            return;
        }
        // the person is signing in there, or that browser is still closing
        if self.look_closing() || self.tool_tries.look.is_some() {
            return;
        }
        self.open_stage(i);
        let Some((n, test)) = self.projects.list[i].next_step() else { return };
        if self.round_too_often(i, n) {
            return;
        }
        // everyone who's needed is still here
        let p = &mut self.projects.list[i];
        let gone: Vec<u64> = p.team.iter().map(|m| m.agent).filter(|a| !self.agents.iter().any(|x| x.id == *a && !x.archived && x.provider.is_real())).collect();
        p.team.retain(|m| !gone.contains(&m.agent));
        // a proven line that lost its tick may still name someone who left
        if !gone.is_empty() || p.item(n).is_some_and(|x| p.member(if test { x.tester } else { x.builder }).is_none()) {
            p.settle_team();
        }
        let Some(x) = p.item(n).cloned() else { return };
        let who = if test { x.tester } else { x.builder };
        if who == 0 {
            let why = if test { "Nobody is left to test. Whoever builds can't also say it works." } else { "Nobody on the team can build any more." };
            self.stop_for(i, Pause::Team { why: why.into() });
            return;
        }
        // the money: only start what fits
        let (usd, tokens) = self.guess_task(who, "", false);
        let priced = self.price_known(who, "");
        let (spent, used) = self.project_spent(&self.projects.list[i]);
        let p = &self.projects.list[i];
        if priced && spent + usd > p.max_usd + 1e-9 {
            self.stop_for(i, Pause::Money { next: usd });
            return;
        }
        if !priced && used + tokens > p.max_tokens {
            self.stop_for(i, Pause::Tokens);
            return;
        }
        let left = p.max_usd - spent;
        let prompt = if test { self.test_prompt(i, &x) } else { self.build_prompt(i, &x) };
        match self.enqueue_task_shown(who, &prompt, "Project", false) {
            Ok(qid) => {
                self.flow_jobs.insert(qid, JobOut::default());
                if priced {
                    self.job_budgets.insert(qid, left);
                }
                let p = &mut self.projects.list[i];
                let mut grants = Vec::new();
                if let Some(x) = p.item_mut(n) {
                    x.st = if test { St::Testing } else { St::Building };
                    grants = std::mem::take(&mut x.grants);
                }
                p.work_job = Some(Job { qid, agent: who, kind: if test { JobKind::Test(n) } else { JobKind::Build(n) }, at: now, steps: Vec::new(), refused: Vec::new(), runs: Vec::new(), grants, heard: 0 });
            }
            Err(e) => self.stop_for(i, Pause::Engine { agent: who, why: e }),
        }
    }

    /// The last net: a line that has had too many steps without a tick, or
    /// that keeps losing it, stops here whatever the reasons were.
    fn round_too_often(&mut self, i: usize, n: u32) -> bool {
        let Some(x) = self.projects.list[i].item(n) else { return false };
        let why = if x.rounds >= ROUNDS {
            format!("It has had {} steps and isn't proven, so I've stopped it.", x.rounds)
        } else if x.lost >= LOST && x.st == St::Recheck {
            format!("It has lost its tick {} times, so I've stopped testing it. The last time: {}.", x.lost, x.problems.join("; "))
        } else {
            return false;
        };
        let tried = if x.tried.is_empty() { String::new() } else { format!("\n\nWhat was tried, the newest last:\n{}", x.tried.iter().map(|t| format!("- {t}")).collect::<Vec<_>>().join("\n")) };
        self.ask_stuck(i, n, format!("{why}{tried}"));
        true
    }

    fn stop_for(&mut self, i: usize, why: Pause) {
        let p = &mut self.projects.list[i];
        p.state = State::Paused;
        let (name, chief) = (p.name.clone(), p.chief);
        let words = match &why {
            Pause::Money { .. } => "The next step could pass the limit you set.".to_string(),
            Pause::Tokens => "It reached the tokens set for agents with no known price.".into(),
            Pause::Engine { why, .. } | Pause::Team { why } => why.clone(),
            Pause::You => String::new(),
        };
        p.pause = Some(why);
        let who = self.agents.iter().position(|a| a.id == chief);
        self.project_notice(i, who, format!("{name} has stopped"), &words);
    }

    fn build_prompt(&self, i: usize, x: &Item) -> String {
        let p = &self.projects.list[i];
        let list: Vec<String> = p.items.iter().filter(|y| y.st != St::LeftOut).map(|y| format!("{}. {} [{}]", y.n, y.text, p.shown(y).words())).collect();
        let before: Vec<String> = p.items.iter().filter(|y| x.after.contains(&y.n) && !y.made.is_empty()).map(|y| format!("Item {}, by {}:\n{}", y.n, y.by.last().map(|b| self.name_of(*b)).unwrap_or_default(), crate::guard::quote(&crate::clip(&y.made, 1200)))).collect();
        let wrong = if x.problems.is_empty() { String::new() } else { format!("\nThis has been worked on before. What's wrong with it now:\n{}\nFind out why, and fix the cause.\n{}", crate::guard::quote(&x.problems.join("\n")), saw_part(x)) };
        // a skill the person chose to do without isn't asked for again
        let (skill, missing) = if x.without { ("", String::new()) } else { ("If it needs a skill you truly don't have, so that what you'd make would be poor, don't fake it: put the skill in \"missing\" with a draft of an agent who has it, and the person decides. Hard or unfamiliar work isn't a reason.\n", format!(", \"missing\": [{MISSING}]")) };
        let what = if x.full { "Your part now: the full run didn't work. Fix what's wrong with the whole.".to_string() } else { format!("Your part now is item {}, and only that: {}", x.n, x.text) };
        format!(
            "{RULES}\n\nThe project: {}. The goal:\n{}\n{}\n{}\n\nIt's finished when all of these are proven:\n{}\n{}\n{what}\n{wrong}\nHow it will be tested, by someone else: {}\n{}{}\nWhat you make goes in {}. Try it yourself before you hand it over: the tester runs it for real, and your word doesn't count as proof. Don't break what's already proven. Don't change plan.md, needs-you.md, report.md or anything in proof/ or from-you/.\nIf you can't go on without the person (an account, a key, a choice that's theirs), don't make something up: put it in \"needs_person\" with exact steps, and do everything else first.\n{HONEST}\n{}\n{skill}\nWhen you're done, end with this JSON:\n{{\"done\": true, \"made\": \"what you made and where it is, in two or three sentences\", \"open\": \"the file in the folder, or the address, the person can open to try the whole thing, or empty\", \"start\": [\"what they'd have to do first to start it, if anything\"], \"writes\": [\"files that running it writes, such as a database\"], \"needs_person\": [{{\"title\": \"...\", \"why\": \"...\", \"kind\": \"do\" or \"give\" or \"look\", \"tell\": \"for look: what they should tell you\", \"steps\": [\"...\"], \"minutes\": 5}}], \"learned\": [\"one thing the others here should know, if any\"]{missing}}}",
            p.name,
            crate::guard::quote(&p.goal),
            format!("{}{}", p.known(), p.said_lately()),
            p.given_list(),
            list.join("\n"),
            p.stage_part(),
            how_to_test(x),
            if before.is_empty() { String::new() } else { format!("\nWhat it builds on:\n{}\n", before.join("\n")) },
            learned_part(p),
            if p.own_folder { "this folder, where it belongs" } else { "work/" },
            self.reach(p, x.builder),
        )
    }

    /// What this agent has to work with, said before it finds out by failing.
    fn reach(&self, p: &Project, agent: u64) -> String {
        let web = if self.agent_by_id(agent).is_some_and(|a| a.web) { "You have a browser for web pages. When the real thing is behind a sign-in, call ask_person_to_sign_in and look at that: what a signed-out page shows may be made differently." } else { "You have no browser." };
        let run = if p.commands { "You may run commands in this folder." } else if p.commands_said == Some(false) { "The person said no to commands in this project. Don't run any, don't try one, and don't ask them for it. You can read and change files here. If it truly can't be done without a command, stop and say which one, with \"done\": false, or \"needs_person\" when you're testing." } else { "You can read and change files here. A command runs only with the person's yes: try the one you need once, and if it's refused Rookery asks them. Carry on meanwhile, and say what you couldn't run." };
        format!("{web} {run} {CANT}{}", p.tried_part(agent))
    }

    fn test_prompt(&self, i: usize, x: &Item) -> String {
        let p = &self.projects.list[i];
        let made = if x.full {
            p.items.iter().filter(|y| !y.full && !y.made.is_empty()).map(|y| format!("Item {}: {}", y.n, crate::truncate(&y.made, 300))).collect::<Vec<_>>().join("\n")
        } else {
            crate::clip(&x.made, 1200)
        };
        let again = match (x.st, x.voids) {
            (St::Recheck, _) => format!("\nIt was proven before, and something behind it changed since ({}). Test it again from the start.\n", crate::truncate(&x.problems.join("; "), 300)),
            (_, v) if v > 0 => format!("\nThe last test proved nothing: {}. This time use the thing for real, and quote what it printed or showed, word for word.\n", x.problems.last().cloned().unwrap_or_default()),
            _ => String::new(),
        };
        let start = if p.try_steps.is_empty() && p.try_it.is_empty() { String::new() } else { format!("\nHow to open it: {} {}\n", p.try_steps.join(". "), p.try_it) };
        let how = if x.by_reading { "Read it all, carefully, and compare it with what it has to be." } else { "Use it for real: run it, open it, send it something. Reading its files isn't a test." };
        let reach = self.reach(p, x.tester);
        let broken = if x.full { "\nIf something is wrong, list the numbers of the items it belongs to in \"broken\"." } else { "" };
        format!(
            "{RULES}\n\nYou are the tester in this project. You didn't build this, and it isn't your job to be kind to it. Try to find out that it doesn't work.\n\nThe project: {}. The goal:\n{}\n{}\nThe line to test, item {}: {}\n\nHow to test it: {}\n{how}\n\nWhat the builder says it made (don't take their word for it):\n{}\n{start}{again}{}\nRules for the test:\n- Don't change or fix the work. If it's wrong, say so. Files you need for testing go in proof/, and so do pictures you take of the screen.\n- Money, mail and anything else that reaches real people only ever in test mode.\n- Rookery records every command you run and what it printed. For each check, \"quote\" is a short piece copied exactly from that output (or from a page you read). Rookery looks it up in its own record, and a check it can't find doesn't count.\n- If you can't test it without the person, say \"needs_person\" and give exact steps.\n- When it doesn't work, the builder gets your \"problems\" and \"checks\" and nothing else of what you saw. So put in them what the real thing has where the work expects something else, in exact words.\n- {HONEST}\n- {reach}{broken}\n\nEnd with only this JSON:\n{{\"result\": \"works\" or \"not_working\" or \"needs_person\", \"checks\": [{{\"did\": \"what you did, in plain words\", \"saw\": \"what happened\", \"quote\": \"exact words from the output\"}}], \"problems\": [\"what's wrong, and how to see it\"], \"broken\": [], \"writes\": [\"files the thing writes when it runs\"], \"needs_person\": [{{\"title\": \"...\", \"why\": \"...\", \"kind\": \"do\" or \"give\" or \"look\", \"tell\": \"for look: what they should tell you\", \"steps\": [\"...\"], \"minutes\": 5}}], \"learned\": []}}",
            p.name,
            crate::guard::quote(&p.goal),
            format!("{}{}", p.known(), p.said_lately()),
            x.n,
            x.text,
            how_to_test(x),
            if made.is_empty() { "    (nothing said)".into() } else { crate::guard::quote(&made) },
            learned_part(p),
        )
    }

    /// Files a job changed, inside the project's folder.
    fn files_of(&self, j: &Job) -> Vec<String> {
        let mut v = Vec::new();
        for r in &j.runs {
            if let Some(s) = crate::changes::load(j.agent, *r) {
                add_new(&mut v, s.files.into_iter().map(|f| f.path).collect());
            }
        }
        v
    }

    fn collect_work(&mut self, i: usize, now: i64) {
        let Some(j) = self.projects.list[i].work_job.clone() else { return };
        let Some(out) = self.ended(&j) else { return };
        // the record and the changes may have grown since the copy above
        let j = self.projects.list[i].work_job.take().unwrap_or(j);
        self.settle_job(i, &j);
        let (n, test) = match j.kind {
            JobKind::Build(n) => (n, false),
            JobKind::Test(n) => (n, true),
            _ => return,
        };
        if self.projects.list[i].item(n).is_none() {
            return;
        }
        let v = json_in(&out.text).unwrap_or(Value::Null);
        for w in texts_of(&v, "writes", 12) {
            let w = w.trim_start_matches("./").to_string();
            // never a name that could hide the work itself
            if self.projects.list[i].folder.join(&w).is_file() && !w.contains("..") && is_data(&w) {
                add_new(&mut self.projects.list[i].outputs, vec![w]);
            }
        }
        for l in texts_of(&v, "learned", 3) {
            self.project_learned(i, &l);
        }
        if let Some(e) = &out.error {
            self.step_failed(i, n, test, &j, e, now);
            self.recheck(i, None);
            return;
        }
        if let Some(x) = self.projects.list[i].item_mut(n) {
            x.rounds = x.rounds.saturating_add(1);
        }
        // a step the engine refused without the person's yes
        let refused = j.refused.iter().find(|r| matters(r)).or(j.refused.first()).cloned();
        let ok = if test { v["result"].as_str() == Some("works") } else { v["done"].as_bool() != Some(false) && !(v.is_null() && out.text.trim().is_empty()) };
        let asks: Vec<Yours> = v["needs_person"].as_array().map(|a| a.iter().filter_map(yours_of).take(4).collect()).unwrap_or_default();
        let files = self.files_of(&j);
        if test {
            self.test_ended(i, n, &j, &v, files, refused, asks, now);
        } else {
            self.build_ended(i, n, &j, &v, &out.text, files, ok, refused, asks);
        }
        self.note_try(i, n, test, j.agent);
        self.recheck(i, Some(n));
        self.papers(i);
    }

    /// One line on what a step came to, for the day the line gets stuck.
    fn note_try(&mut self, i: usize, n: u32, test: bool, agent: u64) {
        let who = self.name_of(agent);
        let Some(x) = self.projects.list[i].item_mut(n).filter(|x| x.st != St::Proven) else { return };
        let what = match (test, x.problems.last()) {
            (true, Some(p)) => format!("{who} tested it: {}", crate::truncate(p, 160)),
            (true, None) => format!("{who} tested it."),
            (false, _) => format!("{who} worked on it: {}", crate::truncate(&x.made, 160)),
        };
        x.tried.push(what);
        if x.tried.len() > 6 {
            x.tried.remove(0);
        }
    }

    /// A step that ended well enough may still have been kept from running
    /// something it needed: one card at a time, and the work goes on.
    fn offer_commands(&mut self, i: usize, n: u32, agent: u64, refused: Option<(String, String, String)>) {
        let p = &self.projects.list[i];
        let Some((action, detail, grant)) = refused.filter(matters) else { return };
        let settled = (p.commands_said == Some(false) && action == crate::project_try::RUNS) || p.asks.iter().any(|a| matches!(&a.kind, AskKind::Allow { detail: d, .. } if a.answer.is_none() || a.answer.as_deref().is_some_and(|w| w.starts_with("Not allowed")) || *d == detail));
        if p.commands || settled {
            return;
        }
        self.ask_allow(i, n, agent, action, detail, grant, true);
    }

    #[allow(clippy::too_many_arguments)]
    fn build_ended(&mut self, i: usize, n: u32, j: &Job, v: &Value, text: &str, files: Vec<String>, ok: bool, refused: Option<(String, String, String)>, asks: Vec<Yours>) {
        let made = {
            let m = text_of(v, "made", 2000);
            if m.is_empty() { crate::clip(&words_in(text), 2000) } else { m }
        };
        let p = &mut self.projects.list[i];
        let open = text_of(v, "open", 300);
        if let Some(o) = opens(&p.folder, &open) {
            p.try_it = o;
            p.try_steps = texts_of(v, "start", 6);
        }
        // the test failed and the fix touched nothing: the same test again
        // could only say the same
        let mut same = false;
        // changes in the person's own folders aren't in the safety copy
        let sees_all = !p.inputs.iter().any(|x| x.may_change);
        if let Some(x) = p.item_mut(n) {
            x.errors = 0;
            if !made.is_empty() {
                x.made = made;
            }
            same = sees_all && x.failed && files.is_empty();
            x.failed = same;
            add_new(&mut x.files, files);
            if !x.by.contains(&j.agent) {
                x.by.push(j.agent);
            }
            x.runs.extend(j.runs.iter().map(|r| (j.agent, *r)));
            x.st = St::Built;
            if x.full {
                // the whole was mended: run it all again
                x.st = St::Todo;
            }
        }
        // whoever built it can't be the one who tests it
        p.settle_team();
        let judge = p.item(n).is_some_and(|x| x.judge);
        // a skill it doesn't have: the line waits for the person to pick who
        let missing: Vec<Hire> = if p.item(n).is_some_and(|x| x.without) { Vec::new() } else { hires_of(v).into_iter().take(1).map(|h| Hire { items: vec![n], builds: true, tests: false, ..h }).collect() };
        if !missing.is_empty() {
            if let Some(x) = p.item_mut(n) {
                x.st = St::Todo;
            }
            for y in asks {
                self.ask_do(i, n, j.agent, y, false);
            }
            if self.add_hires(i, missing) > 0 {
                self.hire_notice(i);
            }
            return;
        }
        if !ok {
            if let Some(x) = self.projects.list[i].item_mut(n) {
                x.st = St::Todo;
            }
        }
        if !ok && asks.is_empty() {
            let says = self.projects.list[i].item(n).map(|x| x.made.clone()).unwrap_or_default();
            if self.no_commands(i, n, j.agent, &j.refused, &says) {
                return;
            }
        }
        if !ok && asks.is_empty() {
            if let Some((action, detail, grant)) = refused.clone().filter(|r| !r.2.is_empty()) {
                self.ask_allow(i, n, j.agent, action, detail, grant, false);
                return;
            }
            // it says it isn't done, and not why: another go, then the person
            self.failed_try(i, n, vec!["The last attempt stopped before it was done.".into()]);
            return;
        }
        if ok {
            self.offer_commands(i, n, j.agent, refused);
        }
        if ok && same {
            if asks.is_empty() {
                let mut problems = self.projects.list[i].item(n).map(|x| x.problems.clone()).unwrap_or_default();
                let none = "The last attempt changed no file, so there was nothing new to test.".to_string();
                problems.retain(|p| *p != none);
                problems.push(none);
                self.failed_try(i, n, problems);
                return;
            }
            // it can't be mended without the person
            if let Some(x) = self.projects.list[i].item_mut(n) {
                x.st = St::Fix;
            }
        }
        // what's finished is tested, whatever else it would like
        for y in asks {
            self.ask_do(i, n, j.agent, y, ok && !same);
        }
        if ok && !same && judge && !self.projects.list[i].asked_about(n) {
            let text = self.projects.list[i].item(n).map(|x| x.text.clone()).unwrap_or_default();
            let made = self.projects.list[i].item(n).map(|x| x.made.clone()).unwrap_or_default();
            self.new_ask(i, Ask { id: 0, kind: AskKind::Judge, title: "Is this right?".into(), why: format!("{text}\n\nOnly you can say. {}", crate::truncate(&made, 400)), steps: Vec::new(), minutes: 0, items: vec![n], hold: false, at: 0, agent: j.agent, answer: None, beside: false, wish: Wish::Do });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn test_ended(&mut self, i: usize, n: u32, j: &Job, v: &Value, files: Vec<String>, refused: Option<(String, String, String)>, asks: Vec<Yours>, now: i64) {
        let p = &self.projects.list[i];
        let folder = p.folder.clone();
        // the tester's own hands: proof/ is fine, data the work writes is
        // fine, the work itself is not
        let touched: Vec<String> = files.iter().filter(|f| !p.paper(f)).cloned().collect();
        let built: Vec<String> = p.items.iter().flat_map(|x| x.files.iter().cloned()).collect();
        let meddled: Vec<String> = touched.iter().filter(|f| built.contains(f) && !is_data(f) && !p.outputs.contains(f)).cloned().collect();
        let fresh: Vec<String> = touched.into_iter().filter(|f| !meddled.contains(f)).collect();
        let pics: Vec<String> = files.iter().filter(|f| p.paper(f) && f.contains("proof/") && matches!(f.rsplit('.').next().unwrap_or("").to_lowercase().as_str(), "png" | "jpg" | "jpeg")).take(4).cloned().collect();
        add_new(&mut self.projects.list[i].outputs, fresh);
        let x = self.projects.list[i].item(n).cloned().unwrap_or_default();
        let result = v["result"].as_str().unwrap_or("");
        let problems = texts_of(v, "problems", 8);
        let names = |v: &[String]| crate::mail::names_list(&v.iter().take(3).cloned().collect::<Vec<_>>());
        let own: Vec<String> = meddled.iter().filter(|f| tester_did(&self.projects.list[i], &j.steps, f)).cloned().collect();
        if !own.is_empty() {
            self.test_void(i, n, format!("the tester changed the work while testing it ({})", names(&own)));
            return;
        }
        // someone else did: what failed still failed, but what worked may not
        if !meddled.is_empty() && result == "works" {
            self.test_void(i, n, format!("the work changed while it was being tested ({}), and the tester didn't do that", names(&meddled)));
            return;
        }
        if result == "works" {
            let claims: Vec<Check> = v["checks"].as_array().map(|a| a.iter().map(|c| Check { did: text_of(c, "did", 300), saw: text_of(c, "saw", 300), quote: text_of(c, "quote", 300), step: 0 }).take(12).collect()).unwrap_or_default();
            match verify(&claims, &j.steps, x.by_reading) {
                Ok(checks) => {
                    let prints = self.projects.list[i].prints_for(n, &j.steps);
                    let (steps, checks) = keep_steps(&j.steps, checks);
                    let p = &mut self.projects.list[i];
                    if let Some(x) = p.item_mut(n) {
                        let lost = x.lost;
                        x.afresh();
                        // a tick that comes and goes is counted on its own
                        x.lost = lost;
                        x.st = St::Proven;
                        x.problems.clear();
                        x.saw.clear();
                        x.proof = Some(Proof { by: j.agent, at: now, checks, steps, prints, pics });
                    }
                    self.proven_now(i, n);
                }
                Err(why) => self.test_void(i, n, why),
            }
            return;
        }
        if result != "not_working" && asks.is_empty() && self.no_commands(i, n, j.agent, &j.refused, &problems.join(" ")) {
            self.test_waits(i, n, "it needs a command, and the person said no to commands");
            return;
        }
        if result != "not_working" && (result == "needs_person" || !asks.is_empty()) {
            // the engine kept it from running something: that's the question
            if asks.is_empty() {
                if let Some((action, detail, grant)) = refused.clone().filter(|r| !r.2.is_empty()) {
                    self.test_waits(i, n, "it wasn't allowed to run something");
                    self.ask_allow(i, n, j.agent, action, detail, grant, false);
                    return;
                }
            }
            let why = if asks.is_empty() { problems.join(" ") } else { asks.iter().map(|y| y.title.clone()).collect::<Vec<_>>().join("; ") };
            if self.test_waits(i, n, &format!("it needed the person ({})", crate::truncate(&why, 300))) >= TRIES {
                self.ask_stuck(i, n, format!("It has been tested {TRIES} times and each time the test needed something from you, or proved nothing. The last time: {}", crate::truncate(&why, 300)));
                return;
            }
            if asks.is_empty() {
                self.ask_do(i, n, j.agent, Yours { title: format!("Help test: {}", crate::truncate(&x.text, 80)), why: if problems.is_empty() { format!("{} can't test this without you.", self.name_of(j.agent)) } else { problems.join(" ") }, ..Default::default() }, false);
            }
            for y in asks {
                self.ask_do(i, n, j.agent, y, false);
            }
            return;
        }
        if result != "not_working" {
            if let Some((action, detail, grant)) = refused.clone().filter(|r| !r.2.is_empty()) {
                self.test_waits(i, n, "it wasn't allowed to run something");
                self.ask_allow(i, n, j.agent, action, detail, grant, false);
                return;
            }
        }
        if result != "not_working" {
            self.test_void(i, n, "it didn't say whether it works".into());
            return;
        }
        let problems = if problems.is_empty() { vec!["The test failed, with no reason given.".into()] } else { problems };
        let mut saw: Vec<String> = v["checks"].as_array().map(|a| a.iter().take(10).map(|c| [text_of(c, "did", 300), text_of(c, "saw", 400), Some(text_of(c, "quote", 400)).filter(|q| !q.is_empty()).map(|q| format!("It said: {q}")).unwrap_or_default()].into_iter().filter(|t| !t.is_empty()).map(|t| sentence(&t)).collect::<Vec<_>>().join(" ")).filter(|t| !t.is_empty()).collect()).unwrap_or_default();
        let notes: Vec<String> = files.iter().filter(|f| self.projects.list[i].paper(f) && f.contains("proof/")).take(6).cloned().collect();
        if !notes.is_empty() {
            saw.push(format!("The tester's notes: {}. Read them.", notes.join(", ")));
        }
        // a full run that breaks says which lines are to blame
        let blame: Vec<u32> = if x.full { numbers_of(v, "broken").into_iter().filter(|b| self.projects.list[i].item(*b).is_some_and(|y| !y.full && y.st == St::Proven)).collect() } else { Vec::new() };
        let (by, to) = (self.name_of(j.agent), self.name_of(x.builder));
        self.projects.list[i].log(format!("\u{201c}{}\u{201d} doesn't work yet: {} {by} sent it back to {to}.", crate::truncate(&x.text, 90), sentence(&crate::truncate(&problems[0], 200))));
        for b in &blame {
            if let Some(y) = self.projects.list[i].item_mut(*b) {
                y.st = St::Fix;
                y.problems = problems.clone();
                y.saw = saw.clone();
            }
        }
        self.failed_try(i, n, problems);
        if let Some(x) = self.projects.list[i].item_mut(n) {
            x.failed = true;
            x.saw = saw;
        }
        // it doesn't work, so it's fixed now; what the tester would like from
        // the person is kept beside it
        self.offer_commands(i, n, j.agent, refused);
        self.drop_beside(i, n, "The tester asked for something newer");
        for y in asks {
            self.ask_do(i, n, j.agent, y, true);
        }
        if !blame.is_empty() {
            if let Some(x) = self.projects.list[i].item_mut(n) {
                x.st = St::Todo;
            }
        }
        let _ = folder;
    }

    /// A test that has to wait for the person: it proved nothing yet, and it
    /// runs again after they answer. Returns how many proved nothing so far.
    fn test_waits(&mut self, i: usize, n: u32, why: &str) -> u8 {
        let Some(x) = self.projects.list[i].item_mut(n) else { return 0 };
        x.voids += 1;
        x.problems = vec![why.to_string()];
        x.st = if x.full { St::Todo } else { St::Built };
        x.voids
    }

    /// Close what was asked beside a line, now that it no longer matters.
    fn drop_beside(&mut self, i: usize, n: u32, why: &str) {
        for a in self.projects.list[i].asks.iter_mut().filter(|a| a.beside && a.answer.is_none() && a.items == [n] && !matches!(a.kind, AskKind::Allow { .. })) {
            a.answer = Some(why.into());
        }
    }

    /// A test that proved nothing. Twice in a row counts as a failed one.
    fn test_void(&mut self, i: usize, n: u32, why: String) {
        let Some(x) = self.projects.list[i].item_mut(n) else { return };
        x.voids += 1;
        x.problems = vec![why.clone()];
        x.st = if x.full { St::Todo } else { St::Built };
        let (voids, text) = (x.voids, x.text.clone());
        self.projects.list[i].log(format!("The test of \u{201c}{}\u{201d} didn't count: {why}. It's being tested again.", crate::truncate(&text, 90)));
        if voids >= 2 && self.projects.list[i].goes_without_commands(n) {
            // the plan said this test needs commands
            let agent = self.projects.list[i].item(n).map(|x| x.tester).unwrap_or(0);
            self.held_without_commands(i, n, agent, format!("\u{201c}{}\u{201d} can't be tested: {why}", crate::truncate(&text, 90)));
        } else if voids >= TRIES {
            self.ask_stuck(i, n, format!("It has been tested {voids} times and nothing was proven: {why}."));
        }
    }

    /// A failed test, or a build that came to nothing.
    fn failed_try(&mut self, i: usize, n: u32, problems: Vec<String>) {
        let Some(x) = self.projects.list[i].item_mut(n) else { return };
        x.tries += 1;
        x.st = St::Fix;
        x.problems = problems;
        if x.tries >= TRIES {
            let (tries, said) = (x.tries, x.problems.join(" "));
            self.ask_stuck(i, n, format!("It has failed {tries} times. The last time: {}", crate::truncate(&said, 400)));
        }
    }

    fn ask_stuck(&mut self, i: usize, n: u32, why: String) {
        if self.projects.list[i].asked_about(n) {
            return;
        }
        let x = self.projects.list[i].item(n).cloned().unwrap_or_default();
        let why = if x.usd >= 0.005 { format!("{why}\n\nThis line has cost {} so far.", crate::spend::money(x.usd)) } else { why };
        self.new_ask(i, Ask { id: 0, kind: AskKind::Stuck, title: format!("Stuck on: {}", crate::truncate(&x.text, 100)), why, steps: Vec::new(), minutes: 0, items: vec![n], hold: false, at: 0, agent: x.builder, answer: None, beside: false, wish: Wish::Do });
    }
    fn ask_do(&mut self, i: usize, n: u32, agent: u64, y: Yours, beside: bool) {
        // they couldn't, and nothing about it is new: never the same card
        let like = |a: &Ask| a.answer.as_deref().is_some_and(|w| w.starts_with(COULDNT)) && (a.title.eq_ignore_ascii_case(&y.title) || crate::showme::alike(&a.title, &y.title) > 0.8);
        if self.projects.list[i].asks.iter().any(like) {
            if !beside {
                self.ask_stuck(i, n, format!("It still needs this, which you couldn't do: {}", sentence(&y.title)));
            }
            return;
        }
        if self.projects.list[i].open_asks().any(|a| a.title == y.title) {
            // two lines need the same thing: it's one ask
            if let Some(a) = self.projects.list[i].asks.iter_mut().find(|a| a.answer.is_none() && a.title == y.title) {
                if !a.items.contains(&n) {
                    a.items.push(n);
                }
                a.beside &= beside;
            }
            return;
        }
        let kind = if y.wish == Wish::Do && y.steps.is_empty() && y.title.trim_end().ends_with('?') { AskKind::Decide } else { AskKind::Do };
        self.new_ask(i, Ask { id: 0, kind, title: y.title, why: y.why, steps: y.steps, minutes: y.minutes, items: vec![n], hold: false, at: 0, agent, answer: None, beside, wish: y.wish });
    }
    #[allow(clippy::too_many_arguments)]
    fn ask_allow(&mut self, i: usize, n: u32, agent: u64, action: String, detail: String, grant: String, beside: bool) {
        let who = self.name_of(agent);
        self.new_ask(i, Ask { id: 0, kind: AskKind::Allow { action, detail, grant }, title: format!("{who} asks to run something"), why: if beside { "It couldn't run this to try the work, so it carried on without. It only runs with your yes." } else { "It's needed for the next step, and it only runs with your yes." }.into(), steps: Vec::new(), minutes: 0, items: vec![n], hold: false, at: 0, agent, answer: None, beside, wish: Wish::Do });
    }

    fn step_failed(&mut self, i: usize, n: u32, test: bool, j: &Job, e: &str, now: i64) {
        use crate::fallback::Why;
        let files = self.files_of(j);
        let back = |x: &mut Item| {
            x.st = match (test, x.full, x.problems.is_empty()) {
                (true, false, _) => St::Built,
                (true, true, _) => St::Todo,
                (false, _, true) => St::Todo,
                (false, _, false) => St::Fix,
            }
        };
        if let Some(x) = self.projects.list[i].item_mut(n) {
            add_new(&mut x.files, if test { Vec::new() } else { files });
            if !test && !j.runs.is_empty() {
                x.runs.extend(j.runs.iter().map(|r| (j.agent, *r)));
                if !x.by.contains(&j.agent) {
                    x.by.push(j.agent);
                }
            }
            // the step's permission wasn't used up
            let since = std::mem::replace(&mut x.grants, j.grants.clone());
            add_new(&mut x.grants, since);
            back(x);
        }
        if e == "the job was stopped" {
            // the person stopped it on Work or in the agent's room
            let who = self.name_of(j.agent);
            let p = &mut self.projects.list[i];
            p.state = State::Paused;
            p.pause = Some(Pause::You);
            p.log(format!("{who}'s step was stopped, so I've paused. What it did so far is kept."));
            return;
        }
        let low = e.to_lowercase();
        if low.contains("budget") && (low.contains("max") || low.contains("exceed") || low.contains("reached")) {
            let next = self.guess_task(j.agent, "", false).0;
            self.stop_for(i, Pause::Money { next });
            return;
        }
        match crate::fallback::classify(e) {
            Some(Why::SignIn | Why::Model | Why::Start) => {
                self.stop_for(i, Pause::Engine { agent: j.agent, why: crate::truncate(e, 300) });
                return;
            }
            Some(Why::RateLimit | Why::Quota) => {
                let at = crate::nightshift::reset_at(e, now).unwrap_or(now + crate::nightshift::LIMIT_WAIT);
                let times = self.projects.list[i].item_mut(n).map(|x| {
                    x.errors += 1;
                    x.errors
                });
                if times.unwrap_or(0) > 4 {
                    self.stop_for(i, Pause::Engine { agent: j.agent, why: crate::truncate(e, 300) });
                    return;
                }
                let who = self.name_of(j.agent);
                let p = &mut self.projects.list[i];
                p.not_before = at;
                p.log(format!("{who} reached a usage limit. Nothing is lost: it goes on by itself {}.", crate::routines::label(at, now)));
                return;
            }
            None => {}
        }
        let who = self.name_of(j.agent);
        let Some(x) = self.projects.list[i].item_mut(n) else { return };
        x.errors += 1;
        x.rounds = x.rounds.saturating_add(1);
        x.tried.push(format!("{who} broke off: {}", crate::truncate(e, 160)));
        if x.tried.len() > 6 {
            x.tried.remove(0);
        }
        if x.errors >= 2 {
            x.errors = 0;
            self.ask_stuck(i, n, format!("{who} broke off twice. The last time: {}", crate::truncate(e, 400)));
        } else {
            self.projects.list[i].not_before = now + if cfg!(test) { 0 } else { 5 };
        }
    }

    /// A line just got its tick.
    fn proven_now(&mut self, i: usize, n: u32) {
        self.drop_beside(i, n, "It works without it");
        let names: std::collections::HashMap<u64, String> = self.agents.iter().map(|a| (a.id, a.name.clone())).collect();
        let p = &self.projects.list[i];
        p.write_proof(n, &|id| names.get(&id).cloned().unwrap_or_else(|| "someone who left".into()));
        let Some(x) = p.item(n).cloned() else { return };
        let (done, all) = (p.proven(), p.counted());
        let by = x.proof.as_ref().map(|p| self.name_of(p.by)).unwrap_or_default();
        self.projects.list[i].log(format!("Proven: {} {by} tested it. {done} of {all}.", sentence(&crate::truncate(&x.text, 160))));
        if x.full {
            return;
        }
        let p = &self.projects.list[i];
        let early = !p.looked && x.early;
        if early {
            let steps = p.try_steps.clone();
            let hold = p.check != CheckIn::OnlyStuck;
            let why = if hold { "Have a look before the rest is built on it. The work waits for you here.".to_string() } else { "Have a look when you like. The work goes on meanwhile.".into() };
            self.new_ask(i, Ask { id: 0, kind: AskKind::Look, title: "The first version works".into(), why, steps, minutes: 0, items: Vec::new(), hold, at: 0, agent: 0, answer: None, beside: false, wish: Wish::Do });
        } else if p.check == CheckIn::EveryStep && !p.all_proven() {
            self.new_ask(i, Ask { id: 0, kind: AskKind::CheckIn, title: format!("{done} of {all} proven"), why: format!("{} The next step starts when you say so.", sentence(&x.text)), steps: Vec::new(), minutes: 0, items: Vec::new(), hold: true, at: 0, agent: 0, answer: None, beside: false, wish: Wish::Do });
        }
    }

    /// Take the tick off every proven line whose files have changed since.
    pub fn recheck(&mut self, i: usize, except: Option<u32>) {
        let ns: Vec<u32> = self.projects.list[i].items.iter().filter(|x| x.st == St::Proven && Some(x.n) != except).map(|x| x.n).collect();
        let mut lost: Vec<(u32, String)> = Vec::new();
        for n in ns {
            let moved = self.projects.list[i].moved_on(n);
            if !moved.is_empty() {
                lost.push((n, moved[0].clone()));
                let judge = self.projects.list[i].item(n).is_some_and(|x| x.judge);
                if let Some(x) = self.projects.list[i].item_mut(n) {
                    x.st = if judge { St::Built } else { St::Recheck };
                    x.lost = x.lost.saturating_add(1);
                    x.problems = vec![format!("{} changed after it was proven", crate::mail::names_list(&moved.iter().take(3).cloned().collect::<Vec<_>>()))];
                }
                if judge && !self.projects.list[i].asked_about(n) {
                    let text = self.projects.list[i].item(n).map(|x| x.text.clone()).unwrap_or_default();
                    self.new_ask(i, Ask { id: 0, kind: AskKind::Judge, title: "Is this still right?".into(), why: format!("{text}\n\nIt has changed since you said yes."), steps: Vec::new(), minutes: 0, items: vec![n], hold: false, at: 0, agent: 0, answer: None, beside: false, wish: Wish::Do });
                }
            }
        }
        if lost.is_empty() {
            return;
        }
        let p = &mut self.projects.list[i];
        let lines: Vec<String> = lost.iter().filter_map(|(n, _)| p.item(*n)).map(|x| format!("\u{201c}{}\u{201d}", crate::truncate(&x.text, 70))).collect();
        let file = lost[0].1.clone();
        let many = lines.len() > 1;
        p.log(format!("{file} changed after {} {} proven, so {} tick and will be tested again{}.", crate::mail::names_list(&lines), if many { "were" } else { "was" }, if many { "they lose their" } else { "it loses its" }, if p.state == State::Finished { " when you say so" } else { "" }));
        self.papers(i);
    }

    /// Test lines again: one the person picked, or all that lost their tick.
    pub fn test_again(&mut self, id: u64, n: Option<u32>) {
        let Some(i) = self.pi(id) else { return };
        let p = &mut self.projects.list[i];
        if let Some(x) = n.and_then(|n| p.item_mut(n)).filter(|x| x.st == St::Proven) {
            x.st = St::Recheck;
            x.problems = vec!["The person asked for another test".into()];
        }
        if p.state == State::Finished {
            p.state = State::Running;
            p.ended = 0;
        }
    }

    pub(crate) fn project_learned(&mut self, i: usize, fact: &str) {
        let (fact, _) = crate::guard::scrub(fact.trim());
        let p = &mut self.projects.list[i];
        if fact.is_empty() || p.learned.iter().any(|l| l.eq_ignore_ascii_case(&fact)) {
            return;
        }
        p.learned.push(crate::truncate(&fact, 300));
        if p.learned.len() > 40 {
            p.learned.remove(0);
        }
    }

    /// A tool call from inside a project's run that shouldn't leave it.
    /// None: nothing special about it.
    pub fn project_tool(&mut self, agent: u64, tool: &str, args: &Value) -> Option<Result<String, String>> {
        let qid = self.running_job(agent)?;
        let id = self.projects.of_job(qid)?;
        match tool {
            "message_agent" | "reply_to_member" | "stop_my_request" => Some(Err("In a project Rookery hands the work on, so there's no messaging. Put what the others should know in your answer.".into())),
            // what they learn here stays with the project
            "remember" => {
                let i = self.pi(id)?;
                self.project_learned(i, args["fact"].as_str().unwrap_or(""));
                Some(Ok("Noted for everyone in this project.".into()))
            }
            _ => None,
        }
    }

    /// After a restart: the runs still in line are owed their answers.
    pub fn projects_restored(&mut self) {
        let jobs: Vec<(u64, u64)> = self.projects.list.iter().flat_map(|p| p.jobs().map(|j| (j.agent, j.qid))).collect();
        for (agent, qid) in jobs {
            if self.job_alive(agent, qid) {
                self.flow_jobs.insert(qid, JobOut::default());
            }
        }
        for i in 0..self.projects.list.len() {
            let lost = self.projects.list[i].try_job.clone().filter(|j| !self.job_alive(j.agent, j.qid));
            if let Some(j) = &lost {
                self.projects.list[i].try_job = None;
                let used = self.job_used(j.qid);
                self.projects.list[i].add_used(j.agent, used.0, used.1);
            }
            let on = self.projects.list[i].try_job.as_ref().map(|j| j.agent);
            // whatever else was being tried is tried again
            for t in self.projects.list[i].trials.iter_mut().filter(|t| t.found == crate::project_try::Found::Trying && !(t.need == crate::project_try::Need::Engine && Some(t.agent) == on)) {
                t.found = crate::project_try::Found::Waiting;
            }
        }
        // jobs that never made it into a queue start over instead of
        // counting as "stopped"
        for i in 0..self.projects.list.len() {
            let lost = self.projects.list[i].work_job.clone().filter(|j| !self.job_alive(j.agent, j.qid));
            if let Some(j) = lost {
                self.settle_job(i, &j);
                let p = &mut self.projects.list[i];
                p.work_job = None;
                if let JobKind::Build(n) | JobKind::Test(n) = j.kind {
                    if let Some(x) = p.item_mut(n) {
                        x.st = if matches!(j.kind, JobKind::Test(_)) && !x.full { St::Built } else if x.problems.is_empty() { St::Todo } else { St::Fix };
                    }
                }
            }
        }
    }
}

/// The plan's own test, or, for a line the person wrote or reworded, the
/// line itself.
fn how_to_test(x: &Item) -> &str {
    if x.test.trim().is_empty() {
        "the plan doesn't say, so work out a fair test from the words of the line itself."
    } else {
        &x.test
    }
}

fn x_full_or_judge_test(p: &Project, n: u32, kind: JobKind) -> bool {
    matches!(kind, JobKind::Test(_)) && p.item(n).is_some_and(|x| x.full)
}

fn after(words: &str) -> String {
    if words.is_empty() { String::new() } else { format!(" They said: {words}") }
}

fn add_new(v: &mut Vec<String>, more: Vec<String>) {
    for m in more {
        if !v.contains(&m) {
            v.push(m);
        }
    }
}

/// What the last failed test saw, for whoever mends it.
fn saw_part(x: &Item) -> String {
    if x.saw.is_empty() {
        String::new()
    } else {
        format!("\nWhat the tester did and saw, the last time it failed:\n{}\n", crate::guard::quote(&x.saw.iter().map(|l| format!("- {l}")).collect::<Vec<_>>().join("\n")))
    }
}

fn learned_part(p: &Project) -> String {
    if p.learned.is_empty() {
        String::new()
    } else {
        format!("\nWhat this project's team has noted. Some of it may be wrong or out of date: when two notes disagree, the later one counts, and what you see yourself counts more:\n{}\n", crate::guard::quote(&p.learned.iter().map(|l| format!("- {l}")).collect::<Vec<_>>().join("\n")))
    }
}

/// With a full stop at the end.
fn sentence(t: &str) -> String {
    let t = t.trim();
    if t.ends_with(['.', '!', '?', '\u{2026}']) { t.to_string() } else { format!("{t}.") }
}

/// Files a program keeps its data in, which change whenever it runs.
fn is_data(f: &str) -> bool {
    let name = f.rsplit('/').next().unwrap_or(f).to_lowercase();
    [".db", ".sqlite", ".sqlite3", ".db-wal", ".db-shm", ".log", ".lock", ".tmp", ".pid", ".cache", ".jsonl", ".csv", ".json", ".pyc", ".tsbuildinfo"].iter().any(|e| name.ends_with(e)) && !["package.json", "tsconfig.json", "manifest.json"].contains(&name.as_str())
}

/// What "Try it now" may open: a file in the project's folder, or a page on
/// this Mac or the web. None for anything else.
pub fn opens(folder: &std::path::Path, what: &str) -> Option<String> {
    let w = what.trim().trim_matches('`');
    if w.is_empty() {
        return None;
    }
    if w.starts_with("http://") || w.starts_with("https://") {
        return (!w.contains(char::is_whitespace)).then(|| w.to_string());
    }
    let p = folder.join(w);
    let real = p.canonicalize().ok()?;
    real.starts_with(folder.canonicalize().ok()?).then(|| w.to_string())
}

/// Keep a key the person gave in a file only they and their agents' code can
/// read, under a name made from what was asked.
fn keep_key(folder: &std::path::Path, title: &str, text: &str) -> Result<(), String> {
    use std::io::Write;
    let name: String = crate::roomfiles::slug(&crate::truncate(title, 30)).replace('-', "_").to_uppercase().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
    let p = folder.join(crate::project_files::KEYS);
    let mut o = std::fs::OpenOptions::new();
    o.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let mut f = o.open(&p).map_err(|e| format!("Couldn't save the key: {e}"))?;
    let has_name = |l: &str| l.split_once('=').is_some_and(|(k, _)| !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
    for l in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let line = if has_name(l) { l.to_string() } else { format!("{name}={l}") };
        writeln!(f, "{line}").map_err(|e| format!("Couldn't save the key: {e}"))?;
    }
    Ok(())
}

/// A change of plan in one line.
pub fn change_words(c: &Change) -> String {
    let mut v = Vec::new();
    let n = |k: usize, one: &str, more: &str| format!("{k} {}", if k == 1 { one } else { more });
    if !c.add.is_empty() {
        v.push(format!("{} added", n(c.add.len(), "line", "lines")));
    }
    if !c.edit.is_empty() {
        v.push(format!("{} changed", n(c.edit.len(), "line", "lines")));
    }
    if !c.remove.is_empty() {
        v.push(format!("{} left out", n(c.remove.len(), "line", "lines")));
    }
    if !c.team.is_empty() {
        v.push(format!("{} on the team", n(c.team.len(), "more agent", "more agents")));
    }
    if !c.hires.is_empty() {
        v.push(format!("{} to fill", n(c.hires.len(), "missing skill", "missing skills")));
    }
    if let Some(l) = c.limit {
        v.push(format!("up to ${l:.2}"));
    }
    crate::mail::names_list(&v)
}

/// Whether the job is in a queue and not done.
pub fn in_line(app: &App, j: &Job) -> Option<QueueState> {
    app.agent_by_id(j.agent)?.queue.iter().find(|q| q.id == j.qid).map(|q| q.state)
}

/// How the answer to a request starts when the person couldn't do it.
pub const COULDNT: &str = "Couldn't";
