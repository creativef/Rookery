//! Projects: give the chief of staff a goal, approve the plan, and a small
//! team works until everything on the "done means" list is proven.
//!
//! - The chief asks a question or two, then writes the plan. Nothing starts
//!   until the person approves it. The chief plans, answers and reports, and
//!   never changes a file (its runs can only read).
//! - One agent builds a line, another tests it. Whoever built it can't test
//!   it. One of them works in the project's folder at a time, so nobody
//!   tests something half changed.
//! - A line is proven only when the tester quotes output that Rookery itself
//!   recorded during that test (`Step`). An agent's word is never enough.
//! - The files behind each proven line are fingerprinted. When one of them
//!   changes later, by anyone, the line loses its tick until it's tested again.
//! - Whatever only the person can do becomes an `Ask`, with exact steps. It
//!   holds up the lines that need it, and the rest carries on.
//!
//! - The plan comes in stages, the riskiest part first. Nothing of a later
//!   stage starts before the one in front of it is proven (project_stages.rs).
//! - What the agents need is tried before the person approves (project_try.rs).
//!
//! This file holds the project itself and what can be worked out from it;
//! `project_run.rs` moves it along, `project_files.rs` keeps its folder, and
//! `projects_ui.rs` draws it.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::Permission;

/// Agents in one project, the chief included: a house has six rooms.
pub const TEAM_MAX: usize = 6;
/// Lines on one "done means" list.
pub const ITEMS_MAX: usize = 24;
/// Failed tests of one line before it comes to the person.
pub const TRIES: u8 = 3;
/// Steps on one line without a tick, for whatever mix of reasons, before it
/// stops and comes to the person.
pub const ROUNDS: u8 = 10;
/// How often a line may lose its tick before it comes to the person.
pub const LOST: u8 = 5;
/// How long a line and its test may be. A cut line is a different line.
pub const LINE_MAX: usize = 700;
pub const TEST_MAX: usize = 1600;
/// How an error starts when a run was going in circles.
pub const CIRCLES: &str = "It was going in circles. ";

fn yes() -> bool {
    true
}

// ------------------------------------------------------------ small parts

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Mode {
    /// The chief picks the team.
    #[default]
    Chief,
    /// The person picks; the chief can only use those.
    Mine,
    /// The person's picks stay, the chief fills in the rest.
    Mix,
}

/// How often the chief checks in.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum CheckIn {
    EveryStep,
    #[default]
    Milestones,
    OnlyStuck,
}

impl CheckIn {
    pub fn words(self) -> &'static str {
        match self {
            CheckIn::EveryStep => "Every step",
            CheckIn::Milestones => "At milestones",
            CheckIn::OnlyStuck => "Only when stuck",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum State {
    /// The chief reads the goal and thinks of its questions.
    Reading,
    /// The questions wait for the person.
    Questions,
    /// The chief is writing the plan.
    Planning,
    /// The plan waits for the person's yes.
    Plan,
    Running,
    /// Nothing new starts; `Project.pause` says why.
    Paused,
    /// Everything is proven; the chief writes the report.
    Reporting,
    Finished,
}

impl State {
    /// The plan has been approved.
    pub fn started(self) -> bool {
        matches!(self, State::Running | State::Paused | State::Reporting | State::Finished)
    }
}

/// Why a project stands still.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum Pause {
    You,
    /// The next step could pass the limit.
    Money { next: f64 },
    /// The same, for agents with no known price.
    Tokens,
    /// An agent's engine can't run (signed out, not installed, no model).
    Engine { agent: u64, why: String },
    /// Someone who has work here is gone.
    Team { why: String },
}

/// Where one line stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum St {
    #[default]
    Todo,
    Building,
    /// Built, waiting for its test.
    Built,
    Testing,
    /// The test found something wrong.
    Fix,
    /// It was proven, and something behind it changed since.
    Recheck,
    Proven,
    /// The person took it off the list.
    LeftOut,
}

/// What the person sees for a line: the state, and what holds it up.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shown {
    NotStarted,
    Building,
    Testing,
    NotWorking,
    NeedsYou,
    WaitingOnYou,
    Recheck,
    Proven,
    LeftOut,
}

impl Shown {
    pub fn words(self) -> &'static str {
        match self {
            Shown::NotStarted => "Not started",
            Shown::Building => "Being built",
            Shown::Testing => "Being tested",
            Shown::NotWorking => "Not working yet",
            Shown::NeedsYou => "Needs you",
            Shown::WaitingOnYou => "Waiting on you",
            Shown::Recheck => "Needs a new test",
            Shown::Proven => "Proven",
            Shown::LeftOut => "Left out",
        }
    }
}

/// One thing an agent did during a run, as Rookery saw it.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Step {
    #[serde(skip)]
    pub id: String,
    pub what: String,
    pub detail: String,
    pub out: String,
    pub failed: bool,
    #[serde(default)]
    pub done: bool,
}

/// One thing the tester checked, tied to a recorded step.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Check {
    pub did: String,
    pub saw: String,
    pub quote: String,
    /// Index into `Proof.steps`.
    pub step: usize,
}

/// A file as it was when a line was proven.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Print {
    pub path: String,
    pub len: u64,
    /// Modified, in nanoseconds: only a shortcut past reading the file.
    pub at: i64,
    pub hash: u64,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Proof {
    /// 0: the person judged it.
    pub by: u64,
    pub at: i64,
    pub checks: Vec<Check>,
    pub steps: Vec<Step>,
    pub prints: Vec<Print>,
    /// Pictures the tester saved, in the project's folder.
    #[serde(default)]
    pub pics: Vec<String>,
}

/// One line of "done means".
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Item {
    pub n: u32,
    pub text: String,
    /// How it will be tested.
    pub test: String,
    /// Reading is enough to test it (proofreading, a comparison of texts).
    #[serde(default)]
    pub by_reading: bool,
    /// Only the person can say whether it's right (taste, a choice).
    #[serde(default)]
    pub judge: bool,
    pub builder: u64,
    pub tester: u64,
    pub after: Vec<u32>,
    /// Which stage it belongs to, from 1. 0 in a project without stages.
    #[serde(default)]
    pub stage: u32,
    /// The first working version is there once this one is proven.
    #[serde(default)]
    pub early: bool,
    /// The last line: one full run, start to finish.
    #[serde(default)]
    pub full: bool,
    pub st: St,
    /// Failed tests in a row.
    pub tries: u8,
    /// Runs that broke off, in a row.
    #[serde(default)]
    pub errors: u8,
    /// Tests that proved nothing, in a row.
    #[serde(default)]
    pub voids: u8,
    /// What the last test found wrong, or why it needs a new one.
    pub problems: Vec<String>,
    /// What the builder said it made.
    pub made: String,
    pub files: Vec<String>,
    /// Who built or fixed it.
    pub by: Vec<u64>,
    /// Its runs that changed files: agent, run (for "See what changed").
    #[serde(default)]
    pub runs: Vec<(u64, u64)>,
    pub proof: Option<Proof>,
    /// Actions the person allowed for its next run.
    #[serde(default)]
    pub grants: Vec<String>,
    /// The person chose to go on without the skill it asked for.
    #[serde(default)]
    pub without: bool,
    /// The person couldn't do what it asked: the chief gets a turn first.
    #[serde(default)]
    pub with_chief: bool,
    /// Its last test failed, and nothing has changed since.
    #[serde(default)]
    pub failed: bool,
    /// Steps since it was last proven, whatever came of them. Only a tick, a
    /// changed line or the person's "Try again" starts it over.
    #[serde(default)]
    pub rounds: u8,
    /// Times it lost its tick since the person last had a say.
    #[serde(default)]
    pub lost: u8,
    /// What the last failed test saw, with the tester's own words from the
    /// output and the notes it left in proof/: the builder works from it.
    #[serde(default)]
    pub saw: Vec<String>,
    /// What those steps came to, the newest last.
    #[serde(default)]
    pub tried: Vec<String>,
    /// What all its steps have cost.
    #[serde(default)]
    pub usd: f64,
}

impl Item {
    /// A new start: every count of what went wrong is back to nothing.
    pub fn afresh(&mut self) {
        self.tries = 0;
        self.errors = 0;
        self.voids = 0;
        self.rounds = 0;
        self.lost = 0;
        self.failed = false;
        self.tried.clear();
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Member {
    pub agent: u64,
    /// What it does here, in a few words.
    pub job: String,
    pub builds: bool,
    pub tests: bool,
    /// The person chose it.
    #[serde(default)]
    pub mine: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum InputKind {
    File,
    Folder,
    Link,
}

/// Something the person gave the project to start from.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Input {
    pub name: String,
    pub kind: InputKind,
    /// Where it came from (or the address).
    pub from: String,
    /// The copy, inside the project's folder. Empty for a link, and before
    /// the folder is made.
    #[serde(default)]
    pub copy: String,
    /// "24 files", "PDF, 2.1 MB".
    pub about: String,
    /// What the chief says it's for.
    #[serde(default)]
    pub used_for: String,
    /// A folder the team may change where it is, instead of reading a copy.
    #[serde(default)]
    pub may_change: bool,
    /// Rookery's own copy of that folder from before.
    #[serde(default)]
    pub before: String,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Question {
    pub text: String,
    pub options: Vec<String>,
    pub answer: String,
}

/// What kind of thing a request asks for.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub enum Wish {
    /// Doing it is enough.
    #[default]
    Do,
    /// A key, a file, an answer to hand over.
    Give,
    /// Look at something and tell: the words say what the team has to know.
    Look(String),
}

/// A sign-in or another stop in an agent's browser while it works on a step.
#[derive(Clone, PartialEq, Debug)]
pub struct Held {
    pub agent: u64,
    /// The same card in the agent's own chat.
    pub card: u64,
    pub kind: crate::browsing::AskKind,
    pub site: String,
    pub line: Option<u32>,
    /// When it gives up waiting.
    pub until: i64,
}

/// What only the person can do, as the plan lists it.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Yours {
    pub title: String,
    pub why: String,
    pub steps: Vec<String>,
    pub minutes: u32,
    pub items: Vec<u32>,
    #[serde(default)]
    pub wish: Wish,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum AskKind {
    /// Something only the person can do.
    Do,
    /// A question to answer in words.
    Decide,
    /// "Does this look right to you?"
    Judge,
    /// An action the engine refused without a yes.
    Allow { action: String, detail: String, grant: String },
    /// A line that failed its tests too many times.
    Stuck,
    /// The first working version can be tried.
    Look,
    /// A check-in after a proven line.
    CheckIn,
    /// Everything in this stage was left out: start the next one anyway?
    Stage(u32),
    /// Lines that can't go on without commands, which the person said no to.
    NoCommands,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Ask {
    pub id: u64,
    pub kind: AskKind,
    pub title: String,
    pub why: String,
    pub steps: Vec<String>,
    pub minutes: u32,
    pub items: Vec<u32>,
    /// Nothing at all goes on until it's answered.
    pub hold: bool,
    pub at: i64,
    pub agent: u64,
    /// How it was answered (None: still open).
    pub answer: Option<String>,
    /// The line it's about goes on meanwhile.
    #[serde(default)]
    pub beside: bool,
    #[serde(default)]
    pub wish: Wish,
}

/// A skill nobody on the project has, with an agent drafted for it. It's only
/// a suggestion: no agent is made until the person says so.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Hire {
    pub id: u64,
    /// Fits after "nobody here can".
    pub skill: String,
    pub why: String,
    /// The lines that need it.
    pub items: Vec<u32>,
    pub name: String,
    pub job: String,
    /// What it's told, on top of what every new agent is told.
    pub told: String,
    pub builds: bool,
    pub tests: bool,
}

/// One line of the talk with the chief. `who` 0 is the person.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Line {
    pub who: u64,
    pub at: i64,
    pub text: String,
}

/// A change of plan waiting for the person's yes.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Change {
    pub id: u64,
    pub why: String,
    pub add: Vec<Item>,
    /// Line number, its new words, its new test.
    pub edit: Vec<(u32, String, String)>,
    pub remove: Vec<u32>,
    pub team: Vec<Member>,
    pub limit: Option<f64>,
    /// Skills the change needs and nobody has: the person picks who, after
    /// saying yes. Lines from `NEW` on are the change's own.
    #[serde(default)]
    pub hires: Vec<Hire>,
    /// Stages it adds after the ones there are.
    #[serde(default)]
    pub stages: Vec<crate::project_stages::Stage>,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Report {
    pub have: String,
    pub untested: Vec<String>,
    pub left: Vec<Yours>,
    pub at: i64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum JobKind {
    Questions,
    Plan,
    Talk,
    Report,
    Build(u32),
    Test(u32),
    /// Whether an agent's engine answers, before the plan is approved.
    Try,
}

/// A run under way (or in line) for the project.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Job {
    pub qid: u64,
    pub agent: u64,
    pub kind: JobKind,
    #[serde(default)]
    pub at: i64,
    /// What Rookery saw it do. Not saved: a run cut off by closing Rookery
    /// starts its record again.
    #[serde(skip)]
    pub steps: Vec<Step>,
    /// Actions it was refused: action, detail, grant.
    #[serde(default)]
    pub refused: Vec<(String, String, String)>,
    /// Its safety copies that show changes.
    #[serde(default)]
    pub runs: Vec<u64>,
    #[serde(default)]
    pub grants: Vec<String>,
    /// How many lines of the talk it was given.
    #[serde(default)]
    pub heard: usize,
}

/// What an agent used here: dollars, and tokens with no known price.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Used {
    pub agent: u64,
    pub usd: f64,
    pub tokens: u64,
}

// ------------------------------------------------------------ the project

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Project {
    pub id: u64,
    pub name: String,
    pub goal: String,
    pub chief: u64,
    pub mode: Mode,
    pub check: CheckIn,
    pub max_usd: f64,
    pub max_tokens: u64,
    pub folder: PathBuf,
    /// The person's own folder, not one Rookery made.
    pub own_folder: bool,
    /// Rookery's copy of that folder from before the team started.
    #[serde(default)]
    pub before: String,
    pub state: State,
    #[serde(default)]
    pub pause: Option<Pause>,
    pub team: Vec<Member>,
    pub items: Vec<Item>,
    pub inputs: Vec<Input>,
    pub questions: Vec<Question>,
    pub yours: Vec<Yours>,
    pub asks: Vec<Ask>,
    pub talk: Vec<Line>,
    /// Lines of the talk the chief has read.
    #[serde(default)]
    pub heard: usize,
    pub change: Option<Change>,
    /// Skills nobody here has, waiting for the person to pick who.
    #[serde(default)]
    pub hires: Vec<Hire>,
    pub report: Option<Report>,
    /// What the person decided, and what the project taught its team.
    #[serde(default)]
    pub decided: Vec<String>,
    #[serde(default)]
    pub learned: Vec<String>,
    /// How to try it: a file in the folder, or a web address.
    #[serde(default)]
    pub try_it: String,
    /// How to start it first, when it needs starting (shown, never run).
    #[serde(default)]
    pub try_steps: Vec<String>,
    #[serde(default)]
    pub looked: bool,
    /// The team may run commands in the folder without asking each time.
    #[serde(default)]
    pub commands: bool,
    /// What the person chose about that. None: they haven't been asked, so a
    /// command that's needed comes to them as a card.
    #[serde(default)]
    pub commands_said: Option<bool>,
    /// The plan's stages, in order. Empty in a project from before stages.
    #[serde(default)]
    pub stages: Vec<crate::project_stages::Stage>,
    /// The stage that's running, from 1.
    #[serde(default)]
    pub stage: u32,
    /// How often this plan went back to the chief to be made smaller.
    #[serde(default)]
    pub resent: u8,
    /// What the plan says the agents need.
    #[serde(default)]
    pub wants: Vec<crate::project_try::Want>,
    /// What Rookery tried of that before the start.
    #[serde(default)]
    pub trials: Vec<crate::project_try::Trial>,
    /// The engine and model that wrote the plan.
    #[serde(default)]
    pub wrote: String,
    #[serde(default)]
    pub try_job: Option<Job>,
    /// Remarks about the team the person chose to leave.
    #[serde(default)]
    pub fit_ok: Vec<String>,
    /// What its agents' browsers wait for right now.
    #[serde(skip)]
    pub waiting: Vec<Held>,
    /// Keep the Mac awake while there is work.
    #[serde(default = "yes")]
    pub awake: bool,
    /// Files that running or testing the work writes (a database, a log).
    #[serde(default)]
    pub outputs: Vec<String>,
    pub used: Vec<Used>,
    #[serde(default)]
    pub chief_job: Option<Job>,
    #[serde(default)]
    pub work_job: Option<Job>,
    /// Why the chief couldn't finish what it was asked (shown with a retry).
    #[serde(default)]
    pub trouble: Option<String>,
    /// Wait until then before starting anything (a rate limit).
    #[serde(default)]
    pub not_before: i64,
    /// What was approved and changed, for plan.md.
    #[serde(default)]
    pub history: Vec<(i64, String)>,
    pub made: i64,
    #[serde(default)]
    pub started: i64,
    #[serde(default)]
    pub ended: i64,
}

impl Project {
    pub fn blank(id: u64, name: &str, goal: &str, chief: u64) -> Project {
        Project {
            id,
            name: name.trim().to_string(),
            goal: goal.trim().to_string(),
            chief,
            mode: Mode::Chief,
            check: CheckIn::Milestones,
            max_usd: 25.0,
            max_tokens: crate::nightshift::DEFAULT_MAX_TOKENS,
            folder: PathBuf::new(),
            own_folder: false,
            before: String::new(),
            state: State::Reading,
            pause: None,
            team: Vec::new(),
            items: Vec::new(),
            inputs: Vec::new(),
            questions: Vec::new(),
            yours: Vec::new(),
            asks: Vec::new(),
            talk: Vec::new(),
            heard: 0,
            change: None,
            hires: Vec::new(),
            report: None,
            decided: Vec::new(),
            learned: Vec::new(),
            try_it: String::new(),
            try_steps: Vec::new(),
            looked: false,
            commands: false,
            commands_said: None,
            stages: Vec::new(),
            stage: 0,
            resent: 0,
            wants: Vec::new(),
            trials: Vec::new(),
            wrote: String::new(),
            try_job: None,
            fit_ok: Vec::new(),
            waiting: Vec::new(),
            awake: true,
            outputs: Vec::new(),
            used: Vec::new(),
            chief_job: None,
            work_job: None,
            trouble: None,
            not_before: 0,
            history: Vec::new(),
            made: crate::mail::now_secs(),
            started: 0,
            ended: 0,
        }
    }

    pub fn item(&self, n: u32) -> Option<&Item> {
        self.items.iter().find(|i| i.n == n)
    }
    pub fn item_mut(&mut self, n: u32) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.n == n)
    }

    /// "3 of 12 proven", and what was left out, which isn't proven either.
    pub fn score(&self) -> String {
        match self.items.len() - self.counted() {
            0 => format!("{} of {} proven", self.proven(), self.items.len()),
            n => format!("{} of {} proven, {n} left out", self.proven(), self.items.len()),
        }
    }
    /// Lines that count: everything not left out.
    pub fn counted(&self) -> usize {
        self.items.iter().filter(|i| i.st != St::LeftOut).count()
    }
    pub fn proven(&self) -> usize {
        self.items.iter().filter(|i| i.st == St::Proven).count()
    }
    pub fn open_asks(&self) -> impl Iterator<Item = &Ask> {
        self.asks.iter().filter(|a| a.answer.is_none())
    }
    /// How many things wait for the person, a change of plan and a money or
    /// engine stop included.
    pub fn needs(&self) -> usize {
        let stop = matches!(self.pause, Some(Pause::Money { .. } | Pause::Tokens | Pause::Engine { .. } | Pause::Team { .. })) as usize;
        self.open_asks().count() + self.change.is_some() as usize + stop + (self.trouble.is_some() as usize) + matches!(self.state, State::Questions | State::Plan) as usize + self.waiting.len() + if self.state.started() { self.hires.len() + self.missed().count() } else { 0 }
    }
    pub fn held(&self) -> bool {
        self.open_asks().any(|a| a.hold)
    }
    /// How many unproven lines wait for these: they themselves, whatever
    /// builds on them, and the full run.
    pub fn behind(&self, lines: &[u32]) -> usize {
        let mut hit: Vec<u32> = lines.to_vec();
        loop {
            let more: Vec<u32> = self.items.iter().filter(|i| !hit.contains(&i.n) && (i.after.iter().any(|a| hit.contains(a)) || (i.full && !hit.is_empty()) || self.waits_for_stage_of(i, &hit))).map(|i| i.n).collect();
            if more.is_empty() {
                break;
            }
            hit.extend(more);
        }
        self.items.iter().filter(|i| hit.contains(&i.n) && !matches!(i.st, St::Proven | St::LeftOut)).count()
    }
    /// An open question holds this line up itself.
    pub fn asked_about(&self, n: u32) -> bool {
        self.open_asks().any(|a| !a.beside && a.items.contains(&n)) || (self.state.started() && self.hires.iter().any(|h| h.items.contains(&n)))
    }

    pub fn member(&self, agent: u64) -> Option<&Member> {
        self.team.iter().find(|m| m.agent == agent)
    }
    pub fn spent(&self) -> f64 {
        self.used.iter().map(|u| u.usd).sum()
    }
    pub fn tokens(&self) -> u64 {
        self.used.iter().map(|u| u.tokens).sum()
    }
    pub fn add_used(&mut self, agent: u64, usd: f64, tokens: u64) {
        if usd <= 0.0 && tokens == 0 {
            return;
        }
        match self.used.iter_mut().find(|u| u.agent == agent) {
            Some(u) => {
                u.usd += usd;
                u.tokens += tokens;
            }
            None => self.used.push(Used { agent, usd, tokens }),
        }
    }

    /// What the chief (or Rookery, in the chief's name) says happened.
    pub fn log(&mut self, text: impl Into<String>) {
        let (who, at) = (self.chief, crate::mail::now_secs());
        self.talk.push(Line { who, at, text: text.into() });
        // the chief wrote it, so it's not news to it
        if self.heard + 1 == self.talk.len() {
            self.heard += 1;
        }
        if self.talk.len() > 400 {
            let cut = self.talk.len() - 400;
            self.talk.drain(..cut);
            self.heard = self.heard.saturating_sub(cut);
            if let Some(j) = &mut self.chief_job {
                j.heard = j.heard.saturating_sub(cut);
            }
        }
    }

    /// The newest line that isn't the person's.
    pub fn latest(&self) -> Option<&Line> {
        self.talk.iter().rev().find(|l| l.who != 0)
    }

    /// What the person sees for one line.
    pub fn shown(&self, i: &Item) -> Shown {
        match i.st {
            St::Building | St::Testing if self.waiting.iter().any(|w| w.line == Some(i.n)) => Shown::NeedsYou,
            St::Proven => Shown::Proven,
            St::LeftOut => Shown::LeftOut,
            St::Building => Shown::Building,
            St::Testing => Shown::Testing,
            _ if self.asked_about(i.n) => Shown::NeedsYou,
            _ if self.waits_on_person(i.n, 0) || self.stage_waits_on_person(i) => Shown::WaitingOnYou,
            St::Built => Shown::Testing,
            St::Fix => Shown::NotWorking,
            St::Recheck => Shown::Recheck,
            St::Todo => Shown::NotStarted,
        }
    }

    /// Something this line comes after waits for the person.
    pub(crate) fn waits_on_person(&self, n: u32, deep: usize) -> bool {
        if deep > ITEMS_MAX {
            return false;
        }
        let Some(i) = self.item(n) else { return false };
        let first: Vec<u32> = if i.full { self.items.iter().filter(|x| !x.full).map(|x| x.n).collect() } else { i.after.clone() };
        first.iter().filter_map(|k| self.item(*k)).filter(|x| x.st != St::Proven && !(i.full && x.st == St::LeftOut)).any(|x| self.asked_about(x.n) || (!i.full && self.waits_on_person(x.n, deep + 1)))
    }

    /// Everything a line comes after is proven (or left out).
    pub fn ready(&self, i: &Item) -> bool {
        let ok = |x: &Item| matches!(x.st, St::Proven | St::LeftOut);
        if i.full {
            self.items.iter().filter(|x| !x.full).all(ok)
        } else {
            self.stage_open(i) && self.behind_it(i, 0)
        }
    }
    /// What a left-out line waited for is still needed by the lines after it:
    /// dropping a middle step doesn't let the last one start first.
    fn behind_it(&self, i: &Item, deep: usize) -> bool {
        deep > ITEMS_MAX
            || i.after.iter().filter_map(|n| self.item(*n)).all(|x| match x.st {
                St::Proven => true,
                St::LeftOut => self.behind_it(x, deep + 1),
                _ => false,
            })
    }

    /// The next step to take in the folder: (line, true for a test).
    pub fn next_step(&self) -> Option<(u32, bool)> {
        if self.held() {
            return None;
        }
        let free = |i: &&Item| !self.asked_about(i.n) && !i.with_chief;
        let first = |st: St| self.items.iter().filter(free).find(|i| i.st == st && !i.full && !(st == St::Built && i.judge)).map(|i| i.n);
        // what's built is tested before anything new starts, and what doesn't
        // work is fixed before that
        if let Some(n) = first(St::Built) {
            return Some((n, true));
        }
        if let Some(n) = first(St::Fix) {
            return Some((n, false));
        }
        if let Some(i) = self.items.iter().filter(free).find(|i| i.st == St::Todo && !i.full && self.ready(i)) {
            return Some((i.n, false));
        }
        if let Some(n) = first(St::Recheck) {
            return Some((n, true));
        }
        // the full run comes last, and again after anything changed
        let full = self.items.iter().filter(free).find(|i| i.full && !matches!(i.st, St::Proven | St::LeftOut) && self.ready(i))?;
        Some((full.n, full.st != St::Fix))
    }

    /// Everything that counts is proven.
    pub fn all_proven(&self) -> bool {
        self.counted() > 0 && self.items.iter().all(|i| matches!(i.st, St::Proven | St::LeftOut))
    }

    /// Give every line a builder and an independent tester from the team.
    /// 0 stands for "nobody can".
    pub fn settle_team(&mut self) {
        let builders: Vec<u64> = self.team.iter().filter(|m| m.builds && m.agent != self.chief).map(|m| m.agent).collect();
        let testers: Vec<u64> = self.team.iter().filter(|m| m.tests && m.agent != self.chief).map(|m| m.agent).collect();
        // someone who only tests is the better tester
        let only: Vec<u64> = testers.iter().copied().filter(|t| !builders.contains(t)).collect();
        for i in self.items.iter_mut().filter(|i| i.st != St::Proven) {
            if !builders.contains(&i.builder) {
                i.builder = builders.first().copied().unwrap_or(0);
            }
            if !testers.contains(&i.tester) || i.tester == i.builder || i.by.contains(&i.tester) {
                let fits = |t: &&u64| **t != i.builder && !i.by.contains(t);
                i.tester = only.iter().find(fits).or(testers.iter().find(fits)).copied().unwrap_or(0);
            }
            if i.full && i.tester == 0 {
                // the full run changes nothing, so any tester will do
                i.tester = only.first().or(testers.first()).copied().unwrap_or(0);
            }
        }
    }

    /// Someone takes the lines a missing skill holds up.
    pub fn fill(&mut self, h: &Hire, agent: u64) {
        match self.team.iter_mut().find(|m| m.agent == agent) {
            Some(m) => {
                m.builds |= h.builds;
                m.tests |= h.tests;
            }
            None => self.team.push(Member { agent, job: crate::truncate(&h.job, 90), builds: h.builds, tests: h.tests, mine: true }),
        }
        for x in self.items.iter_mut().filter(|x| h.items.contains(&x.n) && x.st != St::Proven) {
            if h.builds {
                x.builder = agent;
            } else {
                x.tester = agent;
            }
        }
        self.settle_team();
    }

    /// How many lines still to be proven someone builds, and tests.
    pub fn lines_of(&self, agent: u64) -> (usize, usize) {
        let open = || self.items.iter().filter(|i| !matches!(i.st, St::Proven | St::LeftOut));
        (open().filter(|i| i.builder == agent && !i.full).count(), open().filter(|i| i.tester == agent && !i.judge).count())
    }

    /// Someone on the team who has no line at all, and wasn't the person's pick.
    pub fn drop_idle(&mut self) {
        let idle: Vec<u64> = self.team.iter().filter(|m| !m.mine && self.lines_of(m.agent) == (0, 0)).map(|m| m.agent).collect();
        self.team.retain(|m| !idle.contains(&m.agent));
        self.settle_team();
    }

    /// How many have to step aside before this many can join.
    pub fn over_by(&self, joining: usize) -> usize {
        (self.team.len() + 1 + joining).saturating_sub(TEAM_MAX)
    }

    /// The team and its lines with these drafts on it and `out` off it. Only
    /// what's needed to see who does what: no words, nothing to save.
    fn trial(&self, joining: &[Hire], out: &[u64]) -> Project {
        let mut p = Project::blank(self.id, "", "", self.chief);
        p.team = self.team.iter().filter(|m| !out.contains(&m.agent)).cloned().collect();
        p.items = self.items.iter().filter(|i| i.st != St::LeftOut).map(|i| Item { n: i.n, builder: i.builder, tester: i.tester, by: i.by.clone(), st: i.st, judge: i.judge, full: i.full, ..Default::default() }).collect();
        for (k, h) in joining.iter().enumerate() {
            p.fill(h, u64::MAX - k as u64);
        }
        p.settle_team();
        p
    }

    /// Lines nobody could build, or nobody could test. A proven one counts
    /// too: it may have to be tested again.
    fn uncovered(mut self) -> usize {
        self.items.iter_mut().for_each(|i| i.st = St::Todo);
        self.settle_team();
        self.items.iter().filter(|i| i.builder == 0 || (i.tester == 0 && !i.judge)).count()
    }

    /// Whether these can step aside for the drafts. Nobody leaves in the
    /// middle of a step, and never the last who can test or build a line.
    pub fn can_leave(&self, joining: &[Hire], out: &[u64]) -> bool {
        let there = out.iter().all(|a| *a != self.chief && self.member(*a).is_some());
        let busy = self.work_job.as_ref().is_some_and(|j| out.contains(&j.agent));
        there && !busy && self.trial(joining, out).uncovered() <= self.trial(joining, &[]).uncovered()
    }

    /// Everyone who could step aside for these drafts, the best choice first:
    /// not the person's own picks, then whoever has the fewest lines left, then
    /// whoever has the fewest now.
    /// Each with the lines it would still build and test, and whether it can.
    pub fn leavers(&self, joining: &[Hire]) -> Vec<(Member, (usize, usize), bool)> {
        let then = self.trial(joining, &[]);
        let mut v: Vec<_> = self.team.iter().map(|m| (m.clone(), then.lines_of(m.agent), self.can_leave(joining, &[m.agent]))).collect();
        let now = |a: u64| self.lines_of(a).0 + self.lines_of(a).1;
        v.sort_by_key(|(m, (b, t), ok)| (!ok, m.mine, b + t, now(m.agent)));
        v
    }

    /// Who steps aside so all of these fit: nobody when there's room, None
    /// when it can't be done.
    pub fn who_leaves(&self, joining: &[Hire]) -> Option<Vec<u64>> {
        let n = self.over_by(joining.len());
        if n == 0 {
            return Some(Vec::new());
        }
        let all = self.leavers(joining);
        // six at most on a team, so there are never many ways to choose
        if n > all.len() || all.len() > TEAM_MAX {
            return None;
        }
        let ways = (0..1u32 << all.len()).filter(|w| w.count_ones() as usize == n);
        let picked = |w: u32| (0..all.len()).filter(move |k| w & (1 << k) != 0);
        let mut ways: Vec<u32> = ways.collect();
        ways.sort_by_key(|w| (picked(*w).filter(|k| all[*k].0.mine).count(), picked(*w).map(|k| all[k].1 .0 + all[k].1 .1).sum::<usize>(), picked(*w).sum::<usize>()));
        ways.into_iter().map(|w| picked(w).map(|k| all[k].0.agent).collect::<Vec<_>>()).find(|out| self.can_leave(joining, out))
    }

    /// A line is off the list: a skill only it needed isn't missing any more.
    pub fn no_longer_needs(&mut self, n: u32) {
        self.hires.retain_mut(|h| {
            let had = h.items.contains(&n);
            h.items.retain(|x| *x != n);
            !(had && h.items.is_empty())
        });
    }

    /// What's wrong with the team: (blocks the start, words).
    pub fn gaps(&self) -> Vec<(bool, String)> {
        let mut v = Vec::new();
        if self.team.iter().filter(|m| m.agent != self.chief).count() == 0 {
            return vec![(true, "There's nobody on the team yet.".into())];
        }
        if self.items.iter().any(|i| i.builder == 0) {
            v.push((true, "Nobody on this team can build.".into()));
        }
        let untested = self.items.iter().filter(|i| i.tester == 0 && !i.judge && i.builder != 0).count();
        if untested > 0 {
            v.push((true, "Nobody is left to test. The one who builds can't also be the one who says it works.".into()));
        }
        v
    }

    /// What a change of plan would undo: lines that lose their tick.
    pub fn loses(&self, c: &Change) -> Vec<u32> {
        let mut hit: Vec<u32> = c.edit.iter().map(|e| e.0).collect();
        loop {
            let more: Vec<u32> = self.items.iter().filter(|i| !hit.contains(&i.n) && i.after.iter().any(|a| hit.contains(a))).map(|i| i.n).collect();
            if more.is_empty() {
                break;
            }
            hit.extend(more);
        }
        if !(c.add.is_empty() && c.edit.is_empty()) {
            hit.extend(self.items.iter().filter(|i| i.full && !hit.contains(&i.n)).map(|i| i.n).collect::<Vec<_>>());
        }
        self.items.iter().filter(|i| i.st == St::Proven && hit.contains(&i.n)).map(|i| i.n).collect()
    }

    /// The person said yes to a change.
    pub fn apply(&mut self, c: &Change) {
        let lost = self.loses(c);
        for (n, text, test) in &c.edit {
            if let Some(i) = self.item_mut(*n) {
                i.text = text.clone();
                if !test.trim().is_empty() {
                    i.test = test.clone();
                }
                i.afresh();
                if i.judge {
                    // they said yes to other words
                    i.proof = None;
                }
                // what the last test found is still so
                let was: Vec<String> = i.problems.drain(..).filter(|w| !w.starts_with("The person changed this line.")).collect();
                i.problems = vec![format!("The person changed this line. It now has to be true that: {text}")];
                i.problems.extend(was);
                // something is there already: change it rather than start over
                i.st = if matches!(i.st, St::Todo) { St::Todo } else { St::Fix };
            }
            for a in self.asks.iter_mut().filter(|a| a.answer.is_none() && a.kind == AskKind::NoCommands && a.items.len() > 1) {
                a.items.retain(|x| x != n);
            }
            // a question about the old words is no longer the question
            for a in self.asks.iter_mut().filter(|a| a.answer.is_none() && matches!(a.kind, AskKind::Judge | AskKind::Stuck | AskKind::NoCommands) && a.items == [*n]) {
                a.answer = Some("The line changed".into());
            }
        }
        for n in lost {
            if let Some(i) = self.item_mut(n).filter(|i| i.st == St::Proven) {
                i.st = St::Recheck;
                i.problems = vec!["The plan changed after this was proven.".into()];
            }
        }
        for n in &c.remove {
            if let Some(i) = self.item_mut(*n).filter(|i| !i.full) {
                i.st = St::LeftOut;
            }
            self.no_longer_needs(*n);
            // one card can stand for several lines
            for a in self.asks.iter_mut().filter(|a| a.answer.is_none() && a.kind == AskKind::NoCommands && a.items.len() > 1) {
                a.items.retain(|x| x != n);
            }
            for a in self.asks.iter_mut().filter(|a| a.answer.is_none() && !a.hold && a.items == [*n]) {
                a.answer = Some("No longer needed".into());
            }
        }
        let mut next = self.items.iter().map(|i| i.n).max().unwrap_or(0) + 1;
        if !self.stages.is_empty() {
            self.stages.extend(c.stages.iter().cloned());
        }
        // new lines refer to each other by their place in the change: -1..
        let base = next;
        for i in &c.add {
            let mut i = i.clone();
            i.n = next;
            i.after = i.after.iter().map(|a| if *a >= NEW { base + (a - NEW) } else { *a }).filter(|a| *a < next).collect();
            i.st = St::Todo;
            i.stage = i.stage.min(self.stages.len() as u32);
            // the list stays in the order of its stages
            let at = self.items.iter().position(|x| x.full || x.stage > i.stage).unwrap_or(self.items.len());
            self.items.insert(at, i);
            next += 1;
        }
        let last = self.stages.len() as u32;
        self.items.iter_mut().filter(|i| i.full).for_each(|i| i.stage = last);
        for m in &c.team {
            if self.member(m.agent).is_none() && self.team.len() + 1 < TEAM_MAX {
                self.team.push(m.clone());
            }
        }
        for h in &c.hires {
            let items = h.items.iter().map(|a| if *a >= NEW { base + (a - NEW) } else { *a }).filter(|n| self.item(*n).is_some_and(|x| !matches!(x.st, St::Proven | St::LeftOut))).collect();
            self.hires.push(Hire { items, ..h.clone() });
        }
        if let Some(l) = c.limit {
            self.max_usd = l.max(self.spent());
        }
        self.settle_team();
    }

    /// What the person said in the talk lately: the ones who build and test
    /// don't see the talk itself.
    pub fn said_lately(&self) -> String {
        let mut v: Vec<String> = self.talk.iter().rev().filter(|l| l.who == 0 && !l.text.trim().is_empty()).take(8).map(|l| format!("- {}", crate::truncate(&crate::guard::scrub(&l.text).0, 400))).collect();
        v.reverse();
        if v.is_empty() {
            String::new()
        } else {
            format!("\nWhat the person told the chief lately, the newest last:\n{}\n", crate::guard::quote(&v.join("\n")))
        }
    }

    /// The person's own words and answers, for prompts.
    pub fn known(&self) -> String {
        let mut v: Vec<String> = self.questions.iter().filter(|q| !q.answer.trim().is_empty()).map(|q| format!("- {} {}", q.text, q.answer.trim())).collect();
        v.extend(self.decided.iter().map(|d| format!("- {d}")));
        if v.is_empty() {
            String::new()
        } else {
            format!("\nWhat the person has decided:\n{}\n", v.join("\n"))
        }
    }
}

/// In a change, "after" numbers from here on mean the change's own new lines.
pub const NEW: u32 = 10_000;

// ------------------------------------------------------------ all of them

/// Everything a project's run needs to start.
pub struct RunFor {
    pub id: u64,
    pub folder: PathBuf,
    pub permission: Permission,
    pub grants: Vec<String>,
    /// Other folders the person said the team may change.
    pub dirs: Vec<PathBuf>,
    pub reads_only: bool,
    /// The person said no to commands here.
    pub no_commands: bool,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct SavedTeam {
    pub name: String,
    pub members: Vec<Member>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Store {
    #[serde(default)]
    pub list: Vec<Project>,
    #[serde(default)]
    pub teams: Vec<SavedTeam>,
    /// The page's own state, never saved.
    #[serde(skip)]
    pub ui: crate::projects_ui::Page,
    /// When the projects last moved, to notice the Mac was asleep.
    #[serde(skip)]
    pub last_tick: i64,
    #[serde(skip)]
    pub last_look: i64,
    /// Made-up projects, for pictures: they never move.
    #[serde(skip)]
    pub demo: bool,
}

impl Store {
    pub fn get(&self, id: u64) -> Option<&Project> {
        self.list.iter().find(|p| p.id == id)
    }
    pub fn get_mut(&mut self, id: u64) -> Option<&mut Project> {
        self.list.iter_mut().find(|p| p.id == id)
    }
    /// The project a job belongs to.
    pub fn of_job(&self, qid: u64) -> Option<u64> {
        self.list.iter().find(|p| p.jobs().any(|j| j.qid == qid)).map(|p| p.id)
    }
    fn job_mut(&mut self, qid: u64) -> Option<&mut Job> {
        self.list.iter_mut().find_map(|p| [p.chief_job.as_mut(), p.work_job.as_mut(), p.try_job.as_mut()].into_iter().flatten().find(|j| j.qid == qid))
    }

    pub fn run_for(&self, qid: u64) -> Option<RunFor> {
        let p = self.list.iter().find(|p| p.jobs().any(|j| j.qid == qid))?;
        let j = p.jobs().find(|j| j.qid == qid)?;
        let reads_only = !matches!(j.kind, JobKind::Build(_) | JobKind::Test(_));
        Some(RunFor {
            id: p.id,
            folder: p.folder.clone(),
            // the chief only ever reads
            permission: if reads_only {
                Permission::Ask
            } else if p.commands {
                Permission::Full
            } else {
                Permission::Workspace
            },
            grants: j.grants.clone(),
            dirs: p.inputs.iter().filter(|i| i.may_change && i.kind == InputKind::Folder).map(|i| PathBuf::from(&i.from)).collect(),
            reads_only,
            no_commands: p.no_commands(),
        })
    }

    /// A run called a tool.
    pub fn did(&mut self, qid: u64, id: String, what: String, detail: String) {
        if let Some(j) = self.job_mut(qid) {
            j.steps.push(Step { id, what, detail, ..Default::default() });
            // long runs keep their newest steps
            if j.steps.len() > 400 {
                j.steps.remove(0);
            }
        }
    }
    /// What that call gave back.
    pub fn got(&mut self, qid: u64, id: &str, failed: bool, text: String) {
        if let Some(s) = self.job_mut(qid).and_then(|j| j.steps.iter_mut().rev().find(|s| s.id == id && !s.done)) {
            // it's saved and written to proof/, so never with a key in it
            s.out = crate::guard::scrub(&text).0;
            s.failed = failed;
            s.done = true;
        }
    }
    pub fn asked(&mut self, qid: u64, action: String, detail: String, grant: String) {
        if let Some(j) = self.job_mut(qid) {
            if !j.refused.iter().any(|r| r.1 == detail) {
                j.refused.push((action, detail, grant));
            }
        }
    }

    /// Things waiting for the person, over all projects.
    pub fn needs(&self) -> usize {
        self.list.iter().map(|p| p.needs()).sum()
    }
}

impl Project {
    pub fn no_commands(&self) -> bool {
        self.commands_said == Some(false) && !self.commands
    }
    pub fn jobs(&self) -> impl Iterator<Item = &Job> {
        self.chief_job.iter().chain(self.work_job.iter()).chain(self.try_job.iter())
    }
    /// A run of `agent` changed files (its safety copy is `run`).
    pub fn changed(&mut self, agent: u64, run: u64) {
        if let Some(j) = [self.work_job.as_mut(), self.chief_job.as_mut()].into_iter().flatten().find(|j| j.agent == agent) {
            j.runs.push(run);
        }
    }
}

/// Let a run reach the other folders the person opened to the team.
pub fn reach(spec: &mut crate::engines::RunSpec, codex: bool, dirs: &[PathBuf]) {
    if dirs.is_empty() {
        return;
    }
    if codex {
        let list = dirs.iter().map(|d| format!("{:?}", d.to_string_lossy())).collect::<Vec<_>>().join(",");
        spec.args.insert(1.min(spec.args.len()), format!("sandbox_workspace_write.writable_roots=[{list}]"));
        spec.args.insert(1.min(spec.args.len()), "-c".into());
    } else {
        for d in dirs {
            // before `--allowedTools`, which takes everything after it
            spec.args.insert(1.min(spec.args.len()), d.to_string_lossy().to_string());
            spec.args.insert(1.min(spec.args.len()), "--add-dir".into());
        }
    }
}

// ------------------------------------------------------------ proof

/// Words with every run of blanks made one space, in lower case.
fn plain(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// The command inside `bash -lc '…'`, which Codex wraps every command in.
fn bare(cmd: &str) -> &str {
    let t = cmd.trim();
    for sh in ["bash", "/bin/bash", "zsh", "/bin/zsh", "sh", "/bin/sh"] {
        for f in [" -lc ", " -c "] {
            if let Some(rest) = t.strip_prefix(sh).and_then(|r| r.strip_prefix(f)) {
                return rest.trim().trim_matches(['\'', '"']);
            }
        }
    }
    t
}

fn is_command(s: &Step) -> bool {
    matches!(s.what.as_str(), "Bash" | "Ran")
}

/// The first word of each command in a line of them.
fn words_run(cmd: &str) -> Vec<&str> {
    bare(cmd).split(['\n', ';', '|', '&']).filter_map(|p| p.split_whitespace().find(|w| !w.contains('='))).map(|w| w.rsplit('/').next().unwrap_or(w)).collect()
}

/// A step that used the work, rather than looked at its files.
pub fn used_it(s: &Step) -> bool {
    const LOOKS: [&str; 23] = ["cat", "head", "tail", "less", "more", "grep", "rg", "ls", "find", "sed", "awk", "echo", "printf", "pwd", "cd", "wc", "stat", "file", "tree", "sort", "uniq", "true", "nl"];
    if is_command(s) {
        return words_run(&s.detail).iter().any(|w| !LOOKS.contains(w));
    }
    // the browser, or another tool that acts; never a plain read or search,
    // and never Rookery's own notes
    s.what.starts_with("mcp__") && !s.what.starts_with("mcp__rookery__")
}

/// Whether the tester itself could have changed this file: it wrote it, or it
/// ran something that may have. A file the person was asked to change is
/// theirs, unless the tester wrote it by name.
pub fn tester_did(p: &Project, steps: &[Step], file: &str) -> bool {
    let name = file.rsplit('/').next().unwrap_or(file);
    let looks = |s: &Step| matches!(s.what.as_str(), "Read" | "Grep" | "Glob" | "LS") || s.what.starts_with("mcp__");
    if steps.iter().any(|s| !s.failed && !is_command(s) && !looks(s) && s.detail.contains(name)) {
        return true;
    }
    let theirs = p.asks.iter().any(|a| a.kind == AskKind::Do && (a.title.contains(name) || a.why.contains(name) || a.steps.iter().any(|s| s.contains(name))));
    !theirs && steps.iter().any(|s| !s.failed && is_command(s))
}

/// A refused action worth a question: not one that only looks round.
pub fn matters(r: &(String, String, String)) -> bool {
    !r.2.is_empty() && (!r.2.starts_with("Bash") || used_it(&Step { what: "Bash".into(), detail: r.1.clone(), ..Default::default() }))
}

/// The step only printed words the agent wrote itself.
fn only_said(s: &Step, quote: &str) -> bool {
    is_command(s) && plain(bare(&s.detail)).contains(quote) && words_run(&s.detail).iter().any(|w| matches!(*w, "echo" | "printf" | "cat"))
}

/// Check what a tester claims against what Rookery recorded. Every check it
/// can't back with real output is dropped; none left means nothing is proven.
pub fn verify(claims: &[Check], steps: &[Step], by_reading: bool) -> Result<Vec<Check>, String> {
    let mut out = Vec::new();
    let mut only_read = false;
    for c in claims {
        let q = plain(&c.quote);
        if q.chars().filter(|c| c.is_alphanumeric()).count() < 2 {
            continue;
        }
        let hits: Vec<usize> = steps.iter().enumerate().filter(|(_, s)| s.done && plain(&s.out).contains(&q) && !only_said(s, &q)).map(|(k, _)| k).collect();
        let Some(k) = hits.iter().copied().find(|k| used_it(&steps[*k])).or(hits.first().copied()) else { continue };
        if !by_reading && !used_it(&steps[k]) {
            only_read = true;
        }
        out.push(Check { step: k, ..c.clone() });
    }
    if out.is_empty() {
        return Err("nothing it quoted is in what Rookery recorded during the test".into());
    }
    if !by_reading && !out.iter().any(|c| used_it(&steps[c.step])) {
        let _ = only_read;
        return Err("it read the files but never ran or used the work".into());
    }
    Ok(out)
}

/// The steps a proof keeps: the ones its checks point at, then a few more,
/// each cut to a readable size. Returns the checks pointing at their new places.
pub fn keep_steps(steps: &[Step], checks: Vec<Check>) -> (Vec<Step>, Vec<Check>) {
    let mut keep: Vec<usize> = checks.iter().map(|c| c.step).collect();
    for (k, s) in steps.iter().enumerate() {
        if keep.len() >= 10 {
            break;
        }
        if s.done && used_it(s) && !keep.contains(&k) {
            keep.push(k);
        }
    }
    keep.sort_unstable();
    keep.dedup();
    let short = |k: usize| {
        let s = &steps[k];
        // the quoted part has to stay in sight
        let quote = checks.iter().find(|c| c.step == k).map(|c| c.quote.trim().to_string()).unwrap_or_default();
        let out = around(&s.out, &quote, 700);
        Step { detail: s.detail.chars().take(400).collect(), out, ..s.clone() }
    };
    let kept = keep.iter().map(|k| short(*k)).collect();
    let checks = checks.into_iter().map(|c| Check { step: keep.iter().position(|k| *k == c.step).unwrap_or(0), ..c }).collect();
    (kept, checks)
}

/// About `n` characters of `text` with `quote` among them.
fn around(text: &str, quote: &str, n: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= n {
        return text.trim_end().to_string();
    }
    let first = quote.lines().next().unwrap_or("");
    let at = text.find(first).filter(|_| !first.is_empty()).map(|b| text[..b].chars().count());
    match at {
        Some(a) => {
            let from = a.saturating_sub(n / 3);
            let to = (from + n).min(chars.len());
            let mut t: String = chars[from..to].iter().collect();
            if from > 0 {
                t.insert_str(0, "\u{2026}");
            }
            if to < chars.len() {
                t.push('\u{2026}');
            }
            t
        }
        None => crate::engines::both_ends(text, n),
    }
}

/// Paths in the project's folder that a run read, from its steps.
pub fn files_read(folder: &Path, steps: &[Step]) -> Vec<String> {
    let real = folder.canonicalize().unwrap_or_else(|_| folder.to_path_buf());
    let mut v: Vec<String> = Vec::new();
    for s in steps.iter().filter(|s| s.what == "Read" || is_command(s)) {
        let words: Vec<&str> = if s.what == "Read" { vec![s.detail.as_str()] } else { bare(&s.detail).split(|c: char| c.is_whitespace() || "'\"`;|&()<>=".contains(c)).collect() };
        for w in words.into_iter().filter(|w| !w.is_empty() && !w.starts_with('-')) {
            let p = if Path::new(w).is_absolute() { PathBuf::from(w) } else { folder.join(w) };
            let Ok(p) = p.canonicalize() else { continue };
            if !p.is_file() {
                continue;
            }
            if let Ok(rel) = p.strip_prefix(&real) {
                let rel = rel.to_string_lossy().to_string();
                if !v.contains(&rel) {
                    v.push(rel);
                }
            }
        }
    }
    v
}

// ------------------------------------------------------------ reading answers

/// The JSON object in an answer, wherever it stands in the words around it.
pub fn json_in(text: &str) -> Option<serde_json::Value> {
    let end = text.rfind('}')?;
    // the last object that reads to the end: an answer may show others first
    let starts: Vec<usize> = text.match_indices('{').map(|(i, _)| i).filter(|i| *i < end).collect();
    for s in starts.iter().take(400) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text[*s..=end]) {
            if v.is_object() {
                return Some(v);
            }
        }
    }
    None
}

/// The words of an answer around its JSON.
pub fn words_in(text: &str) -> String {
    let Some(end) = text.rfind('}') else { return text.trim().to_string() };
    for (s, _) in text.match_indices('{').take(400) {
        if s < end && serde_json::from_str::<serde_json::Value>(&text[s..=end]).is_ok_and(|v| v.is_object()) {
            let before = text[..s].trim_end().trim_end_matches("```json").trim_end_matches("```");
            return before.trim().to_string();
        }
    }
    text.trim().to_string()
}

pub fn text_of(v: &serde_json::Value, k: &str, max: usize) -> String {
    crate::clip(v[k].as_str().unwrap_or("").trim(), max)
}
pub fn texts_of(v: &serde_json::Value, k: &str, max: usize) -> Vec<String> {
    match &v[k] {
        serde_json::Value::Array(a) => a.iter().filter_map(|x| x.as_str()).map(|s| crate::clip(s.trim(), 600)).filter(|s| !s.is_empty()).take(max).collect(),
        serde_json::Value::String(s) if !s.trim().is_empty() => vec![crate::clip(s.trim(), 600)],
        _ => Vec::new(),
    }
}
pub fn numbers_of(v: &serde_json::Value, k: &str) -> Vec<u32> {
    let mut n: Vec<u32> = v[k].as_array().map(|a| a.iter().filter_map(|x| x.as_u64().or_else(|| x.as_str().and_then(|s| s.trim_start_matches('#').parse().ok()))).map(|x| x as u32).collect()).unwrap_or_default();
    n.sort_unstable();
    n.dedup();
    n
}
/// The skills an answer says are missing, each with the agent it drafts.
pub fn hires_of(v: &serde_json::Value) -> Vec<Hire> {
    let clean = |x: &serde_json::Value, k: &str, max: usize| crate::guard::scrub(&text_of(x, k, max)).0;
    let one = |x: &serde_json::Value| {
        let skill = clean(x, "skill", 80).trim_end_matches('.').to_string();
        let job = Some(clean(x, "job", 200)).filter(|j| !j.is_empty()).unwrap_or_else(|| skill.clone());
        let (builds, tests) = (x["builds"].as_bool().unwrap_or(false), x["tests"].as_bool().unwrap_or(false));
        (!skill.is_empty()).then(|| Hire { id: 0, why: clean(x, "why", 400), items: numbers_of(x, "items"), name: clean(x, "name", 24).replace(['@', '\n'], ""), job, told: clean(x, "instructions", 1200), builds: builds || !tests, tests, skill })
    };
    v["missing"].as_array().map(|a| a.iter().filter_map(one).take(3).collect()).unwrap_or_default()
}
/// The kind of request. An agent that forgets to say gets it from its words.
fn wish_of(v: &serde_json::Value) -> Wish {
    let tell = text_of(v, "tell", 300);
    match v["kind"].as_str().unwrap_or("") {
        "look" => return Wish::Look(tell),
        "give" => return Wish::Give,
        "do" => return if tell.is_empty() { Wish::Do } else { Wish::Look(tell) },
        _ => {}
    }
    let words = format!("{} {}", v["title"].as_str().unwrap_or(""), texts_of(v, "steps", 12).join(" ")).to_lowercase();
    if !tell.is_empty() || ["tell me", "tell us", "what you see", "what it says", "how many", "paste what"].iter().any(|w| words.contains(w)) { Wish::Look(tell) } else { Wish::Do }
}
pub fn yours_of(v: &serde_json::Value) -> Option<Yours> {
    let title = text_of(v, "title", 120);
    (!title.is_empty()).then(|| Yours { title, why: text_of(v, "why", 400), steps: texts_of(v, "steps", 12), minutes: v["minutes"].as_u64().unwrap_or(0).min(600) as u32, items: numbers_of(v, "holds_up"), wish: wish_of(v) })
}
