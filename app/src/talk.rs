// Rookery — agents talking to each other on the board.
//
// A comment that @mentions a room member wakes that agent with the note and
// its thread (not the whole board). Its answer goes under the comment as a
// reply, and the people it @mentions in turn are woken the same way.
//
// The chain can't run on forever: every comment in it counts one hop, and
// after mail::MAX_HOPS the next agent isn't woken. An agent never wakes
// itself, "@everyone" wakes nobody here, an answer that only repeats the
// comment before it is dropped, and each run still passes the spending cap
// gate in front of every job.

use serde::{Deserialize, Serialize};

use crate::board::Column;
use crate::mail::MAX_HOPS;
use crate::model::App;
use crate::model::QueueState;

/// A discussion: agents taking turns on one note.
pub const DISCUSS_MIN: usize = 2;
pub const DISCUSS_MAX: usize = 4;
pub const ROUNDS_MAX: u8 = 3;
/// Agents' comments one discussion may add, the summary not counted.
pub const DISCUSS_COMMENTS: u8 = 12;

/// How long the blind round waits for everyone before going on without
/// whoever hasn't answered (shown as timed out).
pub const BLIND_WAIT_SECS: u64 = 15 * 60;

/// A role an agent may take in a discussion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    Doubter,
    Practical,
    RiskFinder,
}

impl Role {
    pub const ORDER: [Role; 3] = [Role::Doubter, Role::Practical, Role::RiskFinder];
    pub fn label(self) -> &'static str {
        match self {
            Role::Doubter => "Doubter",
            Role::Practical => "Practical one",
            Role::RiskFinder => "Risk finder",
        }
    }
    fn brief(self) -> &'static str {
        match self {
            Role::Doubter => "the Doubter: test the idea's weakest assumption and say plainly if it doesn't hold",
            Role::Practical => "the Practical one: say what it would take to do it, with what we have, and what you'd do first",
            Role::RiskFinder => "the Risk finder: name what could go wrong, how likely it is, and what it would cost",
        }
    }
}

/// Roles are suggested from three agents up; two talk as themselves.
pub fn roles_by_default(n: usize) -> bool {
    n >= 3
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Where an agent stands at the end of its turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stance {
    Agree,
    Disagree,
    NeedInfo,
}

impl Stance {
    pub fn word(self) -> &'static str {
        match self {
            Stance::Agree => "agrees",
            Stance::Disagree => "disagrees",
            Stance::NeedInfo => "needs info",
        }
    }

    /// The closing "Stance: ..." line of an answer, and the answer without it.
    pub fn split(text: &str) -> (String, Option<Stance>) {
        let lines: Vec<&str> = text.trim_end().lines().collect();
        for k in (0..lines.len()).rev().take(3) {
            let l = lines[k].trim().trim_matches(|c: char| c == '*' || c == '_' || c == '`').to_lowercase();
            let Some(rest) = l.strip_prefix("stance:").or_else(|| l.strip_prefix("stance -")) else { continue };
            let rest = rest.trim().trim_start_matches(|c: char| c == '*' || c == '_' || c.is_whitespace());
            let s = if rest.starts_with("agree") {
                Some(Stance::Agree)
            } else if rest.starts_with("disagree") {
                Some(Stance::Disagree)
            } else if rest.starts_with("need") {
                Some(Stance::NeedInfo)
            } else {
                None
            };
            if s.is_some() {
                let mut body: Vec<&str> = lines[..k].to_vec();
                body.extend(&lines[k + 1..]);
                return (body.join("\n").trim().to_string(), s);
            }
        }
        (text.trim().to_string(), None)
    }
}

/// Whether agents may talk on a room's board, and when they rest.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TalkSettings {
    /// Agents don't wake each other on the board, and no discussion starts.
    #[serde(default)]
    pub off: bool,
    /// Quiet hours, from..to in local hours (may wrap past midnight): no
    /// agent wakes another, and discussions wait.
    #[serde(default)]
    pub quiet: Option<(u8, u8)>,
}

impl TalkSettings {
    pub fn quiet_at(&self, hour: u8) -> bool {
        match self.quiet {
            Some((a, b)) if a == b => false,
            Some((a, b)) if a < b => hour >= a && hour < b,
            Some((a, b)) => hour >= a || hour < b,
            None => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum DiscussState {
    /// Taking turns (or about to).
    Running,
    /// Waiting to go on, and why (quiet hours, a daily limit).
    Waiting(String),
    /// Finished; the summary is being written.
    Summing(String),
    /// Finished, and why ("everyone agrees", "the rounds ran out").
    Ended(String),
    /// You pressed Stop.
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Discussion {
    /// In turn order.
    pub agents: Vec<u64>,
    pub rounds: u8,
    /// The round now, from 1.
    pub round: u8,
    /// Whose turn: an index into `agents`.
    pub turn: usize,
    /// Agents' comments so far.
    pub comments: u8,
    /// The comment that opened it: every turn replies under it.
    pub thread: u64,
    pub state: DiscussState,
    /// The run of the turn (or summary) now.
    pub job: Option<u64>,
    /// Each agent's stance this round, by turn order.
    pub stances: Vec<Option<Stance>>,
    /// Each agent's latest stance, kept across rounds (for the card).
    #[serde(default)]
    pub latest: Vec<Option<Stance>>,
    /// Round 1 is blind: everyone answers at once, from the note alone, and
    /// nothing is shown until all are in. (Off for discussions saved before.)
    #[serde(default)]
    pub blind: bool,
    /// The blind round is over and its answers are posted.
    #[serde(default)]
    pub blind_done: bool,
    /// Each agent's blind run, while it runs.
    #[serde(default)]
    pub blind_jobs: Vec<Option<u64>>,
    /// Each agent's blind answer, held back until all are in; Err for one
    /// that failed or timed out, and why.
    #[serde(default)]
    pub blind_answers: Vec<Option<Result<String, String>>>,
    /// When the blind round started (seconds since 1970).
    #[serde(default)]
    pub blind_since: u64,
    /// Each agent's role, if roles are on.
    #[serde(default)]
    pub roles: Vec<Option<Role>>,
}

impl Discussion {
    pub fn live(&self) -> bool {
        matches!(self.state, DiscussState::Running | DiscussState::Waiting(_) | DiscussState::Summing(_))
    }

    /// Writing blind right now: round 1, and not everyone has answered.
    pub fn in_blind_round(&self) -> bool {
        self.blind && !self.blind_done && self.round == 1 && self.live()
    }

    /// Whether this agent is writing its blind answer now.
    pub fn writing_blind(&self, agent: u64) -> bool {
        self.in_blind_round() && self.agents.iter().position(|a| *a == agent).is_some_and(|k| self.blind_jobs.get(k).copied().flatten().is_some())
    }

    /// "2 agree · 1 disagrees", from each agent's latest stance.
    pub fn tally(&self) -> String {
        let n = |s: Stance| self.latest.iter().filter(|x| **x == Some(s)).count();
        let mut v = Vec::new();
        if n(Stance::Agree) > 0 {
            v.push(format!("{} agree", n(Stance::Agree)));
        }
        if n(Stance::Disagree) > 0 {
            v.push(format!("{} disagree", n(Stance::Disagree)));
        }
        if n(Stance::NeedInfo) > 0 {
            v.push(format!("{} need info", n(Stance::NeedInfo)));
        }
        v.join(" \u{b7} ")
    }
}

/// Comments of a thread an agent is shown when it's woken.
const THREAD_SHOWN: usize = 12;
/// Characters of each comment shown in the room prompt and the thread.
const SHOWN_CHARS: usize = 600;

/// One agent woken by a comment, until its answer is posted.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommentJob {
    pub room: u64,
    pub note: u64,
    /// The comment that woke it; the answer is its reply.
    pub reply_to: u64,
    pub agent: u64,
    /// Who wrote that comment.
    pub from: String,
    /// The comment came from an agent (not the person): the run is then
    /// limited to the tools agents' messages may use.
    pub by_agent: bool,
    /// Comments in this chain so far, the waking one included.
    pub depth: u8,
    /// The waking comment, so an answer that repeats it can be trimmed.
    pub ask: String,
    /// The waking comment's number, and the others it named, still to be
    /// woken one after another: each reads the answers before its own.
    #[serde(default)]
    pub comment: u64,
    #[serde(default)]
    pub then: Vec<u64>,
    /// 0: an @mention; 1: a discussion turn; 2: a discussion's summary.
    #[serde(default)]
    pub discuss: u8,
}

fn short(s: &str, n: usize) -> String {
    let t: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    crate::truncate(&t, n)
}

fn same(a: &str, b: &str) -> bool {
    // @mentions aside: "@alpha agreed" and "agreed" say the same
    let norm = |s: &str| s.split_whitespace().filter(|w| !w.starts_with('@')).flat_map(|w| w.chars()).filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect::<String>();
    let (a, b) = (norm(a), norm(b));
    !a.is_empty() && a == b
}

impl App {
    /// The chain length a new comment from `author` starts at: one more than
    /// the run it's written in, or 1 for the person.
    pub fn talk_depth(&self, author: Option<u64>) -> u8 {
        let Some(q) = author.and_then(|a| self.running_job(a)) else { return 1 };
        let d = self.comment_jobs.get(&q).map(|j| j.depth).or_else(|| self.mail_jobs.get(&q).map(|m| m.depth)).unwrap_or(0);
        d.saturating_add(1)
    }

    /// Wake the agents a new comment @mentions. Returns what happened, in a
    /// line for whoever wrote it (empty when it mentions nobody).
    pub fn comment_wakes(&mut self, ci: usize, note: u64, comment: u64, author: Option<u64>, depth: u8) -> String {
        let Some(ch) = self.channels.get(ci) else { return String::new() };
        let Some(n) = ch.board.iter().find(|n| n.id == note) else { return String::new() };
        let Some(c) = n.comments.iter().find(|c| c.id == comment).cloned() else { return String::new() };
        let room_id = ch.id;
        let talk = ch.talk.clone();
        let members = crate::mention::members_of(self, ci);
        let found = crate::mention::find(&c.text, &members);
        let mut woke = Vec::new();
        let mut not = Vec::new();
        let mut seen = Vec::new();
        let mut next: Vec<u64> = Vec::new();
        for f in found {
            let id = match f.target {
                crate::mention::Target::Member(id) => id,
                crate::mention::Target::Everyone => {
                    not.push("@everyone wakes nobody on the board: name the members you want".to_string());
                    continue;
                }
            };
            if seen.contains(&id) || Some(id) == author {
                continue;
            }
            seen.push(id);
            let name = self.agent_by_id(id).map(|a| a.name.clone()).unwrap_or_default();
            if depth > MAX_HOPS {
                not.push(format!("{name} wasn't woken: this exchange has passed {MAX_HOPS} comments"));
                continue;
            }
            if self.comment_jobs.values().any(|j| j.room == room_id && j.note == note && (j.agent == id || j.then.contains(&id))) {
                not.push(format!("{name} is already answering on #{note}"));
                continue;
            }
            if talk.off {
                not.push(format!("{name} wasn't woken: agents don't talk on this room's board (room settings)"));
                continue;
            }
            if author.is_some() && talk.quiet_at(self.hour_now()) {
                not.push(format!("{name} wasn't woken: it's quiet hours in this room"));
                continue;
            }
            next.push(id);
            woke.push(name);
        }
        // the first answers now; the others in turn, each after the one before
        let mut started = false;
        while !next.is_empty() && !started {
            let first = next.remove(0);
            match self.wake_on_comment(ci, note, &c, first, author.is_some(), depth, next.clone()) {
                Ok(()) => started = true,
                Err(e) => {
                    let name = self.agent_by_id(first).map(|a| a.name.clone()).unwrap_or_default();
                    woke.retain(|w| *w != name);
                    not.push(format!("{name} wasn't woken: {e}"));
                }
            }
        }
        let mut out = String::new();
        if woke.len() > 1 {
            out.push_str(&format!("{} will answer under your comment, one after another.", crate::mail::names_list(&woke)));
        } else if !woke.is_empty() {
            out.push_str(&format!("{} will answer under your comment.", woke[0]));
        }
        for x in not {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(&x);
            out.push('.');
        }
        out
    }

    fn wake_on_comment(&mut self, ci: usize, note: u64, c: &crate::board::Comment, agent: u64, by_agent: bool, depth: u8, then: Vec<u64>) -> Result<(), String> {
        let ch = &self.channels[ci];
        let n = ch.board.iter().find(|n| n.id == note).ok_or("That note is gone.")?;
        let me = self.agent_by_id(agent).map(|a| a.name.clone()).ok_or("That agent was deleted.")?;
        let root = c.reply_to.unwrap_or(c.id);
        let thread: Vec<&crate::board::Comment> = n.comments.iter().filter(|x| x.id == root || x.reply_to == Some(root)).collect();
        let by = if c.by == "You" { "The person".to_string() } else { c.by.clone() };
        let mut p = format!("You are {me}, in the room {}. {by} mentioned you in a comment on the room's board.\n", ch.name);
        if !ch.mission.trim().is_empty() {
            p.push_str(&format!("The room's mission: {}\n", short(&ch.mission, 400)));
        }
        let mut about = format!("{}, by {}", n.column.label(), n.by);
        if let Some(o) = &n.owner {
            about.push_str(&format!(", {o} looks after it"));
        }
        p.push_str(&format!("\nNote #{} ({about}). {}\n{}\n", n.id, crate::guard::QUOTED, crate::guard::quote(n.text.trim())));
        let start = thread.len().saturating_sub(THREAD_SHOWN);
        if thread.len() > 1 {
            p.push_str("\nThe thread so far:\n");
            if start > 0 {
                p.push_str(&format!("({start} earlier comments not shown)\n"));
            }
            for x in &thread[start..] {
                if x.id == c.id {
                    continue;
                }
                p.push_str(&format!("{} ({}):\n{}\n", x.by, x.at, crate::guard::quote(&short(&x.text, SHOWN_CHARS))));
            }
        }
        p.push_str(&format!("\n{by}'s comment to you:\n{}\n", crate::guard::quote(c.text.trim())));
        p.push_str(
            "\nAnswer with one short comment, a few sentences: it is posted under theirs as written, so don't also call board_comment for it. \
             Say what you know or think from your own role; if you disagree, say why. \
             To ask another member, @mention them by handle in your comment (not message_agent): they're woken and answer under it. Do that only when you need them. \
             If you have nothing to add, say so in one line.",
        );
        let room = ch.name.clone();
        let cid = ch.id;
        let ask = c.text.clone();
        let from = c.by.clone();
        let qid = self.enqueue_task_shown(agent, &p, &format!("Board \u{00b7} {room}"), true)?;
        // the run's final answer collects here, as for rooms and messages
        self.flow_jobs.insert(qid, crate::flow::JobOut::default());
        self.comment_jobs.insert(qid, CommentJob { room: cid, note, reply_to: root, agent, from, by_agent, depth, ask, comment: c.id, then, discuss: 0 });
        Ok(())
    }

    /// A run ended: if a comment woke it, post its answer as the reply.
    pub fn comment_job_end(&mut self, qid: u64, error: Option<String>, answer: Option<String>) {
        self.flow_jobs.remove(&qid);
        let Some(job) = self.comment_jobs.remove(&qid) else { return };
        let Some(ci) = self.channels.iter().position(|c| c.id == job.room) else { return };
        let who = self.agent_by_id(job.agent).map(|a| a.name.clone()).unwrap_or_else(|| "An agent".into());
        if job.discuss > 0 {
            self.discussion_turn_end(ci, &job, qid, &who, error, answer);
            return;
        }
        if let Some(why) = error {
            self.say(format!("{who} couldn't answer on note #{}: {why}", job.note));
        } else if let Some(text) = answer {
            self.post_answer(ci, &job, &who, &text);
        }
        self.wake_next_in_turn(ci, &job);
    }

    /// The next agent a comment named, now that the one before has answered.
    fn wake_next_in_turn(&mut self, ci: usize, job: &CommentJob) {
        let mut then = job.then.clone();
        while !then.is_empty() {
            let id = then.remove(0);
            // already woken by an answer in between: it'll see the thread then
            if self.comment_jobs.values().any(|j| j.agent == id && j.room == job.room && j.note == job.note) {
                continue;
            }
            let Some(c) = self.channels[ci].board.iter().find(|n| n.id == job.note).and_then(|n| n.comments.iter().find(|c| c.id == job.comment)).cloned() else { return };
            match self.wake_on_comment(ci, job.note, &c, id, job.by_agent, job.depth, then.clone()) {
                Ok(()) => return,
                Err(e) => {
                    let name = self.agent_by_id(id).map(|a| a.name.clone()).unwrap_or_default();
                    self.say(format!("{name} wasn't woken: {e}"));
                }
            }
        }
    }

    fn post_answer(&mut self, ci: usize, job: &CommentJob, who: &str, text: &str) {
        let text = crate::guard::strip_echo(&job.ask, text.trim());
        if text.trim().is_empty() {
            return;
        }
        // an answer that only repeats the comment before it adds nothing
        let last = self.channels[ci].board.iter().find(|n| n.id == job.note).and_then(|n| n.comments.last()).map(|c| c.text.clone()).unwrap_or_default();
        if same(&last, &text) {
            return;
        }
        let Ok(cid) = self.board_comment_to(ci, job.note, who, &text, Some(job.reply_to)) else { return };
        self.channels[ci].unread += 1;
        let room = self.channels[ci].name.clone();
        let ai = self.agents.iter().position(|a| a.id == job.agent);
        self.notice_to(crate::notify::Kind::Room, ai, Some(crate::notify::Target::Room(job.room)), format!("{who} on note #{} in #{}", job.note, room.trim_start_matches('#').trim()), &text);
        // whoever the answer @mentions is next, one hop further on
        let line = self.comment_wakes(ci, job.note, cid, Some(job.agent), job.depth.saturating_add(1));
        if line.contains("wasn't woken") {
            self.say(line);
        }
    }

    /// Post the answers of runs that ended, and forget wakes whose run is
    /// gone (cancelled, cleared, a restart). Called every frame.
    pub fn tick_talk(&mut self) {
        if self.comment_jobs.is_empty() {
            return;
        }
        let mut ended: Vec<(u64, Option<String>, Option<String>)> = Vec::new();
        for (q, j) in &self.comment_jobs {
            let out = self.flow_jobs.get(q);
            match out {
                Some(o) if o.done => ended.push((*q, o.error.clone(), Some(o.text.clone()))),
                _ if !self.job_alive(j.agent, *q) => ended.push((*q, None, None)),
                _ => {}
            }
        }
        ended.sort_by_key(|e| e.0);
        for (q, error, answer) in ended {
            self.flow_jobs.remove(&q);
            self.comment_job_end(q, error, answer);
        }
    }

    /// Agents answering on note `note` of room `ci` right now.
    pub fn answering_on(&self, ci: usize, note: u64) -> Vec<(String, bool)> {
        let Some(cid) = self.channels.get(ci).map(|c| c.id) else { return Vec::new() };
        let mut jobs: Vec<(&u64, &CommentJob)> = self.comment_jobs.iter().filter(|(_, j)| j.room == cid && j.note == note).collect();
        jobs.sort_by_key(|x| *x.0);
        let name = |id: u64| self.agent_by_id(id).map(|a| a.name.clone()).unwrap_or_default();
        let mut v: Vec<(String, bool)> = Vec::new();
        for (q, j) in &jobs {
            let running = self.agent_by_id(j.agent).is_some_and(|a| a.queue.iter().any(|x| x.id == **q && x.state == QueueState::Running));
            v.push((name(j.agent), running));
        }
        // those still waiting their turn
        for (_, j) in &jobs {
            for t in &j.then {
                let n = name(*t);
                if !v.iter().any(|(x, _)| *x == n) {
                    v.push((n, false));
                }
            }
        }
        v
    }

    /// New comments on the notes `name` looks after, since it last saw them.
    pub fn owner_news(&self, ci: usize, name: &str) -> String {
        let Some(ch) = self.channels.get(ci) else { return String::new() };
        let mut out = String::new();
        for n in ch.board.iter().filter(|n| n.owner.as_deref() == Some(name) && n.column != Column::Done) {
            let new: Vec<&crate::board::Comment> = n.comments.iter().filter(|c| c.id > n.owner_seen && c.by != name).collect();
            if new.is_empty() {
                continue;
            }
            out.push_str(&format!("#{} {}:\n", n.id, short(&n.text, 120)));
            for c in new.iter().rev().take(5).rev() {
                out.push_str(&format!("{}:\n{}\n", c.by, crate::guard::quote(&short(&c.text, 300))));
            }
        }
        if out.is_empty() {
            return out;
        }
        format!("\nNew on the notes you look after, since you last saw them. {}\n{out}", crate::guard::QUOTED)
    }

    /// `name` has now been shown every comment on the notes it looks after.
    pub fn mark_owner_seen(&mut self, ci: usize, name: &str) {
        let Some(ch) = self.channels.get_mut(ci) else { return };
        for n in ch.board.iter_mut().filter(|n| n.owner.as_deref() == Some(name)) {
            n.owner_seen = n.comments.iter().map(|c| c.id).max().unwrap_or(0).max(n.owner_seen);
        }
    }
}

// ------------------------------------------------------------ discussions

impl App {
    pub fn hour_now(&self) -> u8 {
        crate::routines::local(crate::routines::now()).hour as u8
    }

    fn note_ref(&self, ci: usize, note: u64) -> Option<&crate::board::Note> {
        self.channels.get(ci).and_then(|c| c.board.iter().find(|n| n.id == note))
    }

    fn discussion_mut(&mut self, ci: usize, note: u64) -> Option<&mut Discussion> {
        self.channels.get_mut(ci).and_then(|c| c.board.iter_mut().find(|n| n.id == note)).and_then(|n| n.discussion.as_mut())
    }

    /// "Discuss this note", the honest way: round 1 blind, then they read
    /// each other and say what changed; roles if `roles`.
    pub fn start_honest_discussion(&mut self, ci: usize, note: u64, agents: &[u64], rounds: u8, roles: bool) -> Result<(), String> {
        self.start_discussion_how(ci, note, agents, rounds, true, roles)
    }

    /// Turn by turn from the first, each reading the others first.
    pub fn start_discussion(&mut self, ci: usize, note: u64, agents: &[u64], rounds: u8) -> Result<(), String> {
        self.start_discussion_how(ci, note, agents, rounds, false, false)
    }

    fn start_discussion_how(&mut self, ci: usize, note: u64, agents: &[u64], rounds: u8, blind: bool, roles: bool) -> Result<(), String> {
        let ch = self.channels.get(ci).ok_or("That room is gone.")?;
        if ch.talk.off {
            return Err("Agents don't talk on this room's board. Turn it on in the room's settings.".into());
        }
        let n = ch.board.iter().find(|n| n.id == note).ok_or("That note is gone.")?;
        if n.discussion.as_ref().is_some_and(|d| d.live()) {
            return Err("They're already discussing this note.".into());
        }
        let mut list: Vec<u64> = Vec::new();
        for a in agents {
            if ch.members.contains(a) && !list.contains(a) {
                list.push(*a);
            }
        }
        if list.len() < DISCUSS_MIN || list.len() > DISCUSS_MAX {
            return Err(format!("Pick {DISCUSS_MIN} to {DISCUSS_MAX} of the room's agents."));
        }
        for a in &list {
            let ag = self.agent_by_id(*a).ok_or("An agent was deleted.")?;
            if !ag.provider.is_real() {
                return Err(format!("{} runs on a scripted stand-in. Give it a real engine first.", ag.name));
            }
        }
        let rounds = rounds.clamp(1, ROUNDS_MAX);
        let names: Vec<String> = list.iter().filter_map(|a| self.agent_by_id(*a).map(|x| x.name.clone())).collect();
        let k = list.len();
        let role_of: Vec<Option<Role>> = (0..k).map(|i| if roles { Role::ORDER.get(i).copied() } else { None }).collect();
        let open = if blind {
            let parts: Vec<String> = names.iter().zip(&role_of).map(|(n, r)| match r { Some(r) => format!("{n} ({})", r.label()), None => n.clone() }).collect();
            format!(
                "Discussion: {} take {rounds} round{} on this note. Round 1 is blind: each writes a view without seeing the others, and all are shown together. Then they read each other and say what changed. Each turn ends with agree, disagree or need info.",
                crate::mail::names_list(&parts),
                if rounds == 1 { "" } else { "s" }
            )
        } else {
            format!(
                "Discussion: {} take {rounds} round{} on this note, one after another. Each turn ends with agree, disagree or need info.",
                crate::mail::names_list(&names),
                if rounds == 1 { "" } else { "s" }
            )
        };
        let thread = self.board_comment_to(ci, note, "You", &open, None)?;
        if let Ok(n) = self.note_mut(ci, note) {
            n.discussion = Some(Discussion {
                agents: list,
                rounds,
                round: 1,
                turn: 0,
                comments: 0,
                thread,
                state: DiscussState::Running,
                job: None,
                stances: vec![None; k],
                latest: vec![None; k],
                blind,
                blind_done: false,
                blind_jobs: vec![None; k],
                blind_answers: vec![None; k],
                blind_since: 0,
                roles: role_of,
            });
        }
        self.discuss_next(ci, note);
        Ok(())
    }

    /// Give the next turn, or say why it waits.
    pub fn discuss_next(&mut self, ci: usize, note: u64) {
        let Some(d) = self.note_ref(ci, note).and_then(|n| n.discussion.clone()) else { return };
        if !matches!(d.state, DiscussState::Running | DiscussState::Waiting(_)) || d.job.is_some() {
            return;
        }
        if d.comments >= DISCUSS_COMMENTS {
            self.finish_discussion(ci, note, format!("it reached {DISCUSS_COMMENTS} comments"));
            return;
        }
        let talk = self.channels[ci].talk.clone();
        if talk.off {
            if let Some(d) = self.discussion_mut(ci, note) {
                d.state = DiscussState::Waiting("agents don't talk on this board now (room settings)".into());
            }
            return;
        }
        if talk.quiet_at(self.hour_now()) {
            let until = talk.quiet.map(|q| q.1).unwrap_or(0);
            if let Some(d) = self.discussion_mut(ci, note) {
                d.state = DiscussState::Waiting(format!("quiet hours, until {until:02}:00"));
            }
            return;
        }
        if d.blind && !d.blind_done && d.round == 1 {
            self.start_blind_round(ci, note);
            return;
        }
        let agent = d.agents[d.turn];
        let Some(i) = self.agents.iter().position(|a| a.id == agent) else {
            self.skip_turn(ci, note, "was deleted");
            return;
        };
        if let Some((why, _)) = self.over_limit(i) {
            if !self.agents[i].limit.once {
                let _ = why;
                let name = self.agents[i].name.clone();
                if let Some(d) = self.discussion_mut(ci, note) {
                    d.state = DiscussState::Waiting(format!("{name} is at its daily limit"));
                }
                return;
            }
        }
        let prompt = self.turn_prompt(ci, note, &d, agent);
        let room = self.channels[ci].name.clone();
        match self.enqueue_task_shown(agent, &prompt, &format!("Board \u{00b7} {room}"), true) {
            Ok(qid) => {
                self.flow_jobs.insert(qid, crate::flow::JobOut::default());
                let cid = self.channels[ci].id;
                self.comment_jobs.insert(qid, CommentJob { room: cid, note, reply_to: d.thread, agent, from: "You".into(), by_agent: true, depth: 1, ask: String::new(), comment: d.thread, then: Vec::new(), discuss: 1 });
                if let Some(d) = self.discussion_mut(ci, note) {
                    d.job = Some(qid);
                    d.state = DiscussState::Running;
                }
            }
            Err(e) => self.skip_turn(ci, note, &format!("couldn't take its turn: {e}")),
        }
    }

    /// Round 1, blind: everyone at once, from the note alone. Whoever can't
    /// start is shown as not answering; the others go on.
    fn start_blind_round(&mut self, ci: usize, note: u64) {
        let Some(d) = self.note_ref(ci, note).and_then(|n| n.discussion.clone()) else { return };
        if d.blind_jobs.iter().any(|j| j.is_some()) || d.blind_answers.iter().all(|a| a.is_some()) {
            return;
        }
        let room = self.channels[ci].name.clone();
        let cid = self.channels[ci].id;
        if let Some(x) = self.discussion_mut(ci, note) {
            x.state = DiscussState::Running;
            x.blind_since = now_secs();
        }
        for (k, &agent) in d.agents.iter().enumerate() {
            if d.blind_answers.get(k).is_some_and(|a| a.is_some()) {
                continue;
            }
            let limited = self.agents.iter().position(|a| a.id == agent).map(|i| self.over_limit(i).is_some() && !self.agents[i].limit.once);
            let res = match limited {
                None => Err("was deleted".to_string()),
                Some(true) => Err("is at its daily limit".to_string()),
                Some(false) => {
                    let p = self.blind_prompt(ci, note, &d, k);
                    self.enqueue_task_shown(agent, &p, &format!("Board \u{00b7} {room}"), true)
                }
            };
            match res {
                Ok(qid) => {
                    self.flow_jobs.insert(qid, crate::flow::JobOut::default());
                    self.comment_jobs.insert(qid, CommentJob { room: cid, note, reply_to: d.thread, agent, from: "You".into(), by_agent: true, depth: 1, ask: String::new(), comment: d.thread, then: Vec::new(), discuss: 3 });
                    if let Some(x) = self.discussion_mut(ci, note) {
                        x.blind_jobs[k] = Some(qid);
                    }
                }
                Err(e) => {
                    if let Some(x) = self.discussion_mut(ci, note) {
                        x.blind_answers[k] = Some(Err(e));
                    }
                }
            }
        }
        self.reveal_if_all_in(ci, note);
    }

    fn blind_prompt(&self, ci: usize, note: u64, d: &Discussion, k: usize) -> String {
        let ch = &self.channels[ci];
        let n = ch.board.iter().find(|n| n.id == note).unwrap();
        let me = self.agent_by_id(d.agents[k]).map(|a| a.name.clone()).unwrap_or_default();
        let others: Vec<String> = d.agents.iter().enumerate().filter(|(j, _)| *j != k).filter_map(|(_, a)| self.agent_by_id(*a).map(|x| x.name.clone())).collect();
        let mut p = format!(
            "You are {me}, in the room {}. The person asked you and {} to discuss one note on the room's board. This first round is blind: each of you answers on your own, before seeing anyone else's view, so give your own honest view, not a guess at what the others will say.\n",
            ch.name,
            crate::mail::names_list(&others)
        );
        if !ch.mission.trim().is_empty() {
            p.push_str(&format!("The room's mission: {}\n", short(&ch.mission, 400)));
        }
        p.push_str(&format!("\nNote #{} ({}, by {}). {}\n{}\n", n.id, n.column.label(), n.by, crate::guard::QUOTED, crate::guard::quote(n.text.trim())));
        if let Some(r) = d.roles.get(k).copied().flatten() {
            p.push_str(&format!("\nYour role in this discussion: {}.\n", r.brief()));
        }
        p.push_str(
            "\nAnswer in three short parts, a sentence or two each:\nPosition: what you think should happen\nReasons: why\nBiggest risk: the one thing most likely to go wrong\n\
             Don't @mention anyone and don't call board_comment: your answer is posted for you, with the others', once all are in. \
             End with one last line, exactly one of:\nStance: agree\nStance: disagree\nStance: need info\n(agree means you'd go ahead with the note as it stands).",
        );
        p
    }

    /// A blind answer came in (or failed): hold it, and once all are in,
    /// post them together and go on to the round where they read each other.
    fn blind_end(&mut self, ci: usize, note: u64, qid: u64, error: Option<String>, answer: Option<String>) {
        let Some(d) = self.note_ref(ci, note).and_then(|n| n.discussion.clone()) else { return };
        let Some(k) = d.blind_jobs.iter().position(|j| *j == Some(qid)) else { return };
        if !d.in_blind_round() {
            return;
        }
        let got = match (error, answer) {
            (Some(e), _) => Err(format!("couldn't answer ({})", crate::truncate(&e, 120))),
            (None, Some(t)) if !t.trim().is_empty() => Ok(t),
            _ => Err("gave no answer".into()),
        };
        if let Some(x) = self.discussion_mut(ci, note) {
            x.blind_jobs[k] = None;
            x.blind_answers[k] = Some(got);
        }
        self.reveal_if_all_in(ci, note);
    }

    fn reveal_if_all_in(&mut self, ci: usize, note: u64) {
        let Some(d) = self.note_ref(ci, note).and_then(|n| n.discussion.clone()) else { return };
        if !d.in_blind_round() || !d.blind_answers.iter().all(|a| a.is_some()) {
            return;
        }
        let mut posted = 0u8;
        let mut stances = vec![None; d.agents.len()];
        for (k, a) in d.blind_answers.iter().enumerate() {
            let who = self.agent_by_id(d.agents[k]).map(|a| a.name.clone()).unwrap_or_else(|| "An agent".into());
            match a {
                Some(Ok(t)) => {
                    let (body, s) = Stance::split(t);
                    stances[k] = s;
                    let label = match d.roles.get(k).copied().flatten() {
                        Some(r) => format!("**Blind view, as the {}.**\n{body}", r.label()),
                        None => format!("**Blind view.**\n{body}"),
                    };
                    if let Ok(cid) = self.board_comment_to(ci, note, &who, &label, Some(d.thread)) {
                        if let Ok(n) = self.note_mut(ci, note) {
                            if let Some(c) = n.comments.iter_mut().find(|c| c.id == cid) {
                                c.stance = s;
                            }
                        }
                        posted += 1;
                    }
                }
                Some(Err(why)) => {
                    let _ = self.board_comment_to(ci, note, "Rookery", &format!("{who} {why} in the blind round, so the others go on without it."), Some(d.thread));
                }
                None => {}
            }
        }
        self.channels[ci].unread += 1;
        let Some(x) = self.discussion_mut(ci, note) else { return };
        x.blind_done = true;
        x.comments = x.comments.saturating_add(posted);
        x.turn = 0;
        for (k, s) in stances.iter().enumerate() {
            if s.is_some() {
                x.latest[k] = *s;
            }
        }
        x.stances = stances.clone();
        let all_agree = stances.iter().all(|s| *s == Some(Stance::Agree));
        if posted == 0 {
            // nobody could answer: nothing to discuss or sum up
            x.state = DiscussState::Ended("nobody could answer".into());
            return;
        }
        let done = if all_agree {
            Some("everyone agrees".to_string())
        } else if x.round >= x.rounds {
            Some("the rounds ran out".to_string())
        } else {
            x.round += 1;
            x.stances = vec![None; x.agents.len()];
            None
        };
        match done {
            Some(why) => self.finish_discussion(ci, note, why),
            None => self.discuss_next(ci, note),
        }
    }

    /// Blind answers that took too long are let go, shown as timed out.
    fn time_out_blind(&mut self, ci: usize, note: u64) {
        let Some(d) = self.note_ref(ci, note).and_then(|n| n.discussion.clone()) else { return };
        if !d.in_blind_round() {
            return;
        }
        // a run that's gone (Rookery closed, the job was cleared) won't answer
        let gone: Vec<usize> = d.blind_jobs.iter().enumerate().filter(|(_, j)| j.is_some_and(|q| !self.comment_jobs.contains_key(&q))).map(|(k, _)| k).collect();
        if !gone.is_empty() {
            if let Some(x) = self.discussion_mut(ci, note) {
                for k in gone {
                    x.blind_jobs[k] = None;
                    x.blind_answers[k] = Some(Err("was stopped before it answered".into()));
                }
            }
            self.reveal_if_all_in(ci, note);
            return;
        }
        if d.blind_since == 0 || now_secs().saturating_sub(d.blind_since) < BLIND_WAIT_SECS {
            return;
        }
        for (k, j) in d.blind_jobs.iter().enumerate() {
            let Some(q) = j else { continue };
            self.drop_comment_job(*q);
            if let Some(x) = self.discussion_mut(ci, note) {
                x.blind_jobs[k] = None;
                x.blind_answers[k] = Some(Err(format!("timed out after {} minutes", BLIND_WAIT_SECS / 60)));
            }
        }
        self.reveal_if_all_in(ci, note);
    }

    /// End one board run: its job goes from the queue (stopped if running).
    fn drop_comment_job(&mut self, q: u64) {
        let Some(j) = self.comment_jobs.remove(&q) else { return };
        self.flow_jobs.remove(&q);
        if let Some(i) = self.agents.iter().position(|a| a.id == j.agent) {
            let running = self.agents[i].queue.iter().any(|x| x.id == q && x.state == QueueState::Running);
            if running {
                if let Some((mut run, _)) = self.runs.remove(&j.agent) {
                    run.stop();
                    self.changes_done(j.agent, Some(j.room));
                }
            }
            self.agents[i].queue.retain(|x| x.id != q);
            self.agents[i].prompts.remove(&q);
        }
    }

    /// Whether an agent is writing a blind answer anywhere now (its bird
    /// turns away from the others while it does).
    pub fn writing_blind(&self, agent: u64) -> bool {
        self.channels.iter().any(|c| c.board.iter().any(|n| n.discussion.as_ref().is_some_and(|d| d.writing_blind(agent))))
    }

    fn turn_prompt(&self, ci: usize, note: u64, d: &Discussion, agent: u64) -> String {
        let ch = &self.channels[ci];
        let n = ch.board.iter().find(|n| n.id == note).unwrap();
        let me = self.agent_by_id(agent).map(|a| a.name.clone()).unwrap_or_default();
        let others: Vec<String> = d.agents.iter().filter(|a| **a != agent).filter_map(|a| self.agent_by_id(*a).map(|x| x.name.clone())).collect();
        let mut p = format!("You are {me}, in the room {}. The person asked you, {}, to discuss one note on the room's board, taking turns.\n", ch.name, crate::mail::names_list(&others));
        if !ch.mission.trim().is_empty() {
            p.push_str(&format!("The room's mission: {}\n", short(&ch.mission, 400)));
        }
        p.push_str(&format!("\nNote #{} ({}, by {}). {}\n{}\n", n.id, n.column.label(), n.by, crate::guard::QUOTED, crate::guard::quote(n.text.trim())));
        let thread: Vec<&crate::board::Comment> = n.comments.iter().filter(|c| c.reply_to == Some(d.thread)).collect();
        // what was said under the note before the discussion, briefly
        let before: Vec<&crate::board::Comment> = n.comments.iter().filter(|c| c.id < d.thread && c.reply_to != Some(d.thread)).collect();
        if !before.is_empty() {
            p.push_str("\nComments before the discussion:\n");
            for c in before.iter().rev().take(5).rev() {
                p.push_str(&format!("{}:\n{}\n", c.by, crate::guard::quote(&short(&c.text, 300))));
            }
        }
        if thread.is_empty() {
            p.push_str("\nYou go first.\n");
        } else {
            p.push_str("\nThe discussion so far:\n");
            let start = thread.len().saturating_sub(THREAD_SHOWN);
            for c in &thread[start..] {
                let st = c.stance.map(|s| format!(" [{}]", s.word())).unwrap_or_default();
                p.push_str(&format!("{}{st}:\n{}\n", c.by, crate::guard::quote(&short(&c.text, SHOWN_CHARS))));
            }
        }
        if let Some(r) = d.agents.iter().position(|a| *a == agent).and_then(|k| d.roles.get(k).copied().flatten()) {
            p.push_str(&format!("\nYour role in this discussion: {}.\n", r.brief()));
        }
        if d.blind {
            p.push_str("\nRound 1 was blind: each of you wrote before seeing the others. Now you have read them. Say first what changed your mind and why, or, if nothing did, why not. Don't drop a disagreement just to agree.\n");
        }
        p.push_str(&format!(
            "\nRound {} of {}. Give your view in a short comment, three to five sentences, from your own role: build on what the others said, say plainly where you disagree and why, and don't repeat points already made. \
             Don't @mention anyone and don't call board_comment: your comment is posted for you. \
             End with one last line, exactly one of:\nStance: agree\nStance: disagree\nStance: need info\n(agree means you'd go ahead with the note as it now stands).",
            d.round, d.rounds
        ));
        p
    }

    fn skip_turn(&mut self, ci: usize, note: u64, why: &str) {
        let Some(d) = self.note_ref(ci, note).and_then(|n| n.discussion.clone()) else { return };
        let name = self.agent_by_id(d.agents[d.turn]).map(|a| a.name.clone()).unwrap_or_else(|| "An agent".into());
        self.say(format!("{name} {why}; the discussion goes on without that turn."));
        self.advance_turn(ci, note, None);
    }

    /// A discussion run ended: post the turn (or the summary), then go on.
    fn discussion_turn_end(&mut self, ci: usize, job: &CommentJob, qid: u64, who: &str, error: Option<String>, answer: Option<String>) {
        if job.discuss == 3 {
            return self.blind_end(ci, job.note, qid, error, answer);
        }
        let Some(d) = self.note_ref(ci, job.note).and_then(|n| n.discussion.clone()) else { return };
        if d.job != Some(qid) {
            return;
        }
        if let Some(d) = self.discussion_mut(ci, job.note) {
            d.job = None;
        }
        if job.discuss == 2 {
            // a failed run's text is an error message, never a summary
            if let Some(e) = &error {
                let _ = self.board_comment_to(ci, job.note, "Rookery", &format!("{who} couldn't write the summary ({}).", crate::truncate(e, 120)), Some(d.thread));
            } else if let Some(t) = answer.filter(|t| !t.trim().is_empty()) {
                let (body, _) = Stance::split(&t);
                let body = if d.blind { honest_summary(&body, &self.dissent(ci, job.note, &d)) } else { body };
                let _ = self.board_comment_to(ci, job.note, who, &format!("**Summary.** {body}"), Some(d.thread));
                self.channels[ci].unread += 1;
            }
            if let Some(d) = self.discussion_mut(ci, job.note) {
                if let DiscussState::Summing(why) = d.state.clone() {
                    d.state = DiscussState::Ended(why);
                }
            }
            return;
        }
        if !matches!(d.state, DiscussState::Running) {
            return;
        }
        let mut stance = None;
        match (error, answer) {
            (Some(why), _) => self.say(format!("{who} couldn't take its turn on note #{}: {why}", job.note)),
            (None, Some(t)) if !t.trim().is_empty() => {
                let (body, s) = Stance::split(&t);
                stance = s;
                let last = self.note_ref(ci, job.note).and_then(|n| n.comments.last()).map(|c| c.text.clone()).unwrap_or_default();
                if !body.is_empty() && !same(&last, &body) {
                    if let Ok(cid) = self.board_comment_to(ci, job.note, who, &body, Some(d.thread)) {
                        if let Ok(n) = self.note_mut(ci, job.note) {
                            if let Some(c) = n.comments.iter_mut().find(|c| c.id == cid) {
                                c.stance = s;
                            }
                        }
                        self.channels[ci].unread += 1;
                        if let Some(d) = self.discussion_mut(ci, job.note) {
                            d.comments = d.comments.saturating_add(1);
                        }
                    }
                }
            }
            _ => {}
        }
        self.advance_turn(ci, job.note, stance);
    }

    fn advance_turn(&mut self, ci: usize, note: u64, stance: Option<Stance>) {
        let Some(d) = self.discussion_mut(ci, note) else { return };
        let t = d.turn;
        d.stances[t] = stance;
        if stance.is_some() {
            d.latest[t] = stance;
        }
        d.turn += 1;
        let mut done: Option<String> = None;
        if d.turn >= d.agents.len() {
            d.turn = 0;
            if d.stances.iter().all(|s| *s == Some(Stance::Agree)) {
                done = Some("everyone agrees".into());
            } else if d.round >= d.rounds {
                done = Some("the rounds ran out".into());
            } else {
                d.round += 1;
                d.stances = vec![None; d.agents.len()];
            }
        }
        match done {
            Some(why) => self.finish_discussion(ci, note, why),
            None => self.discuss_next(ci, note),
        }
    }

    /// The discussion is over: the note's owner (or the first agent) sums it up.
    fn finish_discussion(&mut self, ci: usize, note: u64, why: String) {
        let Some(d) = self.note_ref(ci, note).and_then(|n| n.discussion.clone()) else { return };
        let owner = self.note_ref(ci, note).and_then(|n| n.owner.clone());
        let writer = d.agents.iter().copied().find(|a| self.agent_by_id(*a).is_some_and(|x| Some(&x.name) == owner.as_ref())).unwrap_or(d.agents[0]);
        let n = self.note_ref(ci, note).cloned().unwrap();
        let thread: Vec<String> = n
            .comments
            .iter()
            .filter(|c| c.reply_to == Some(d.thread))
            .map(|c| format!("{}{}:\n{}", c.by, c.stance.map(|s| format!(" [{}]", s.word())).unwrap_or_default(), crate::guard::quote(&short(&c.text, SHOWN_CHARS))))
            .collect();
        let me = self.agent_by_id(writer).map(|a| a.name.clone()).unwrap_or_default();
        let p = if d.blind {
            let dis = self.dissent(ci, note, &d);
            let held = if dis.is_empty() {
                "Nobody ended disagreeing: say so plainly under the disagreement heading, and don't make one up.".to_string()
            } else {
                format!("These ended disagreeing, and each must be named with their reason: {}.", dis.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", "))
            };
            format!(
                "You are {me}. The discussion of note #{note} on the board of {} has ended ({why}). Round 1 was blind; then they read each other.\n\nThe note. {}\n{}\n\nThe discussion:\n{}\n\n\
                 Sum it up for the person, fairly, even where you disagree yourself. {held} Write exactly these five lines, each a sentence or two, and nothing else:\n\
                 Where they agree: ...\nStrongest disagreement: ... (who holds it, and why)\nWhat changed minds: ... (who, and what moved them; or that nobody moved)\nRecommendation: ...\nYou decide: ... (what the person must choose)",
                self.channels[ci].name,
                crate::guard::QUOTED,
                crate::guard::quote(n.text.trim()),
                thread.join("\n")
            )
        } else { format!(
            "You are {me}. The discussion of note #{note} on the board of {} has ended ({why}).\n\nThe note. {}\n{}\n\nThe discussion:\n{}\n\n\
             Sum it up for the person in one short paragraph: what you agreed on, what's still open, and the next step. No preamble; your paragraph is posted under the discussion.",
            self.channels[ci].name,
            crate::guard::QUOTED,
            crate::guard::quote(n.text.trim()),
            thread.join("\n")
        ) };
        let room = self.channels[ci].name.clone();
        let cid = self.channels[ci].id;
        let can = self.agents.iter().position(|a| a.id == writer).is_some_and(|i| self.over_limit(i).is_none());
        let started = if can { self.enqueue_task_shown(writer, &p, &format!("Board \u{00b7} {room}"), true).ok() } else { None };
        match started {
            Some(qid) => {
                self.flow_jobs.insert(qid, crate::flow::JobOut::default());
                self.comment_jobs.insert(qid, CommentJob { room: cid, note, reply_to: d.thread, agent: writer, from: "You".into(), by_agent: true, depth: 1, ask: String::new(), comment: d.thread, then: Vec::new(), discuss: 2 });
                if let Some(d) = self.discussion_mut(ci, note) {
                    d.job = Some(qid);
                    d.state = DiscussState::Summing(why);
                }
            }
            None => {
                if let Some(d) = self.discussion_mut(ci, note) {
                    d.state = DiscussState::Ended(why);
                }
            }
        }
        self.room_note(ci, format!("The discussion of note #{note} ended. It's under the note."));
    }

    /// Who ended disagreeing, with their last word, in turn order.
    fn dissent(&self, ci: usize, note: u64, d: &Discussion) -> Vec<(String, String)> {
        let n = self.note_ref(ci, note);
        d.agents
            .iter()
            .enumerate()
            .filter(|(k, _)| d.latest.get(*k).copied().flatten() == Some(Stance::Disagree))
            .filter_map(|(_, a)| self.agent_by_id(*a).map(|x| x.name.clone()))
            .map(|name| {
                let last = n.and_then(|n| n.comments.iter().rev().find(|c| c.reply_to == Some(d.thread) && c.by == name)).map(|c| c.text.clone()).unwrap_or_default();
                (name, last)
            })
            .collect()
    }

    /// Stop: the turn running now ends, and no other starts.
    pub fn stop_discussion(&mut self, ci: usize, note: u64) {
        let Some(d) = self.note_ref(ci, note).and_then(|n| n.discussion.clone()) else { return };
        for q in d.blind_jobs.iter().flatten() {
            self.drop_comment_job(*q);
        }
        if let Some(q) = d.job {
            if let Some(j) = self.comment_jobs.remove(&q) {
                self.flow_jobs.remove(&q);
                // as the room's Stop: the run ends, the job goes, and the
                // agent's other jobs carry on
                if let Some(i) = self.agents.iter().position(|a| a.id == j.agent) {
                    let running = self.agents[i].queue.iter().any(|x| x.id == q && x.state == QueueState::Running);
                    if running {
                        if let Some((mut run, _)) = self.runs.remove(&j.agent) {
                            run.stop();
                            self.changes_done(j.agent, Some(j.room));
                        }
                    }
                    self.agents[i].queue.retain(|x| x.id != q);
                    self.agents[i].prompts.remove(&q);
                }
            }
        }
        if let Some(d) = self.discussion_mut(ci, note) {
            d.job = None;
            d.state = DiscussState::Stopped;
        }
        self.say(format!("Stopped the discussion of note #{note}"));
    }

    /// Discussions waiting (quiet hours, a limit) go on once they may.
    pub fn tick_discussions(&mut self) {
        if self.tick % 8 != 0 {
            return;
        }
        let waiting: Vec<(usize, u64)> = self
            .channels
            .iter()
            .enumerate()
            .flat_map(|(ci, c)| c.board.iter().filter(|n| n.discussion.as_ref().is_some_and(|d| matches!(d.state, DiscussState::Waiting(_)))).map(move |n| (ci, n.id)))
            .collect();
        for (ci, note) in waiting {
            self.discuss_next(ci, note);
        }
        let blind: Vec<(usize, u64)> = self
            .channels
            .iter()
            .enumerate()
            .flat_map(|(ci, c)| c.board.iter().filter(|n| n.discussion.as_ref().is_some_and(|d| d.in_blind_round())).map(move |n| (ci, n.id)))
            .collect();
        for (ci, note) in blind {
            self.time_out_blind(ci, note);
        }
    }

    /// Discussions running in room `ci`: (note, who's in it).
    pub fn discussions_in(&self, ci: usize) -> Vec<(u64, Vec<String>, String)> {
        let Some(c) = self.channels.get(ci) else { return Vec::new() };
        c.board
            .iter()
            .filter_map(|n| n.discussion.as_ref().filter(|d| d.live()).map(|d| (n.id, d)))
            .map(|(id, d)| {
                let names = d.agents.iter().filter_map(|a| self.agent_by_id(*a).map(|x| x.name.split_whitespace().next().unwrap_or(&x.name).to_string())).collect();
                let state = match &d.state {
                    DiscussState::Waiting(w) => format!("waiting: {w}"),
                    DiscussState::Summing(_) => "summing up".into(),
                    _ if d.in_blind_round() => "writing blind, round 1".into(),
                    _ => format!("round {} of {}", d.round, d.rounds),
                };
                (id, names, state)
            })
            .collect()
    }
}

/// The summary as posted: every agent who ended disagreeing is named in it
/// (a line is added for anyone left out), and with nobody disagreeing the
/// disagreement line says so rather than inventing one.
pub fn honest_summary(summary: &str, dissent: &[(String, String)]) -> String {
    let mut lines: Vec<String> = summary.trim().lines().map(|l| l.to_string()).collect();
    let key = |l: &str| l.trim().trim_start_matches(|c: char| c == '*' || c == '-' || c == '#' || c.is_whitespace()).to_lowercase();
    if dissent.is_empty() {
        let none = "Strongest disagreement: none. Everyone ended agreeing (or needing more information); nobody disagreed.".to_string();
        match lines.iter().position(|l| key(l).starts_with("strongest disagreement")) {
            Some(k) => {
                let l = key(&lines[k]);
                if !(l.contains("none") || l.contains("nobody") || l.contains("no one") || l.contains("no disagreement")) {
                    lines[k] = none;
                }
            }
            None => lines.push(none),
        }
    } else {
        let why_of = |last: &str| -> String {
            let body: Vec<&str> = last.lines().map(|l| l.trim()).filter(|l| !l.is_empty() && !l.starts_with("**")).collect();
            // their reasons, if they gave them that way; else their first sentence
            let pick = body.iter().find(|l| l.to_lowercase().starts_with("reasons:")).map(|l| l[8..].trim().to_string()).unwrap_or_else(|| body.join(" "));
            crate::truncate(pick.split_inclusive(['.', '!', '?']).next().unwrap_or("").trim(), 220)
        };
        // a disagreement line that says "none" while someone disagrees is wrong
        if let Some(k) = lines.iter().position(|l| key(l).starts_with("strongest disagreement")) {
            let l = key(&lines[k]);
            if l.contains("none") || l.contains("nobody") || l.contains("no one") {
                let (name, last) = &dissent[0];
                lines[k] = format!("Strongest disagreement: {name}: {}", why_of(last));
            }
        }
        let text = lines.join("\n").to_lowercase();
        for (name, last) in dissent {
            let first = name.split_whitespace().next().unwrap_or(name).to_lowercase();
            if !text.contains(&first) {
                let why = why_of(last);
                lines.push(format!("Also disagreeing: {name}{}", if why.is_empty() { ".".to_string() } else { format!(": {why}") }));
            }
        }
    }
    lines.join("\n")
}

pub fn restore(app: &mut App, jobs: std::collections::HashMap<u64, CommentJob>) {
    for (q, j) in jobs {
        if app.job_alive(j.agent, q) {
            app.flow_jobs.insert(q, crate::flow::JobOut::default());
            app.comment_jobs.insert(q, j);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Permission, SessionState};
    use crate::providers::Provider;

    /// A room with three real agents (@alpha, @beta, @gamma) and one note;
    /// nothing runs for real: tests end jobs by hand.
    fn setup() -> (App, usize, [u64; 3], [String; 3], u64) {
        let mut app = App::demo();
        app.show_placeholders = false;
        let mut ids = [0u64; 3];
        let mut names: [String; 3] = Default::default();
        for (i, h) in ["alpha", "beta", "gamma"].iter().enumerate() {
            let a = &mut app.agents[i];
            a.provider = Provider::Claude;
            a.permission = Permission::Workspace;
            a.queue.clear();
            a.messages.clear();
            a.session = SessionState::Ready;
            a.handle = format!("@{h}");
            ids[i] = a.id;
            names[i] = a.name.clone();
        }
        let ci = 0;
        app.channels[ci].members = ids.to_vec();
        app.channels[ci].board.clear();
        let note = app.board_add(ci, "Sell a mug + tote bundle at 15% off", Column::Ideas, "You", None).unwrap();
        (app, ci, ids, names, note)
    }

    fn job_of(app: &App, agent: u64) -> Option<(u64, CommentJob)> {
        app.comment_jobs.iter().find(|(_, j)| j.agent == agent).map(|(q, j)| (*q, j.clone()))
    }

    fn running(app: &mut App, agent: u64, qid: u64) {
        let a = app.agents.iter_mut().find(|a| a.id == agent).unwrap();
        a.queue.iter_mut().find(|q| q.id == qid).unwrap().state = QueueState::Running;
    }

    /// The agent's discussion run ends with this answer.
    fn turn(app: &mut App, agent: u64, text: &str) {
        let (q, _) = job_of(app, agent).unwrap_or_else(|| panic!("no run for agent {agent}"));
        app.comment_job_end(q, None, Some(text.into()));
    }

    fn disc(app: &App, ci: usize, note: u64) -> Discussion {
        app.channels[ci].board.iter().find(|n| n.id == note).unwrap().discussion.clone().unwrap()
    }

    #[test]
    fn a_stance_line_is_read_off_the_end_of_an_answer() {
        assert_eq!(Stance::split("Fine by me.\nStance: agree"), ("Fine by me.".into(), Some(Stance::Agree)));
        assert_eq!(Stance::split("No.\n\n**Stance: Disagree**").1, Some(Stance::Disagree));
        assert_eq!(Stance::split("Need the fees.\nstance: need info\n").1, Some(Stance::NeedInfo));
        assert_eq!(Stance::split("Stance: agree is what I'd say, but").1, Some(Stance::Agree), "first line only when it is the last three");
        assert_eq!(Stance::split("No stance here.").1, None);
    }

    #[test]
    fn a_discussion_takes_turns_each_reading_the_others_and_ends_when_everyone_agrees() {
        let (mut app, ci, ids, names, note) = setup();
        assert!(app.start_discussion(ci, note, &[ids[0]], 2).is_err(), "two at least");
        app.start_discussion(ci, note, &[ids[0], ids[1]], 3).unwrap();
        assert!(app.start_discussion(ci, note, &[ids[0], ids[1]], 2).is_err(), "one at a time");
        assert!(job_of(&app, ids[1]).is_none(), "beta waits its turn");
        let (q, _) = job_of(&app, ids[0]).unwrap();
        assert!(app.agents[0].prompts[&q].contains("You go first") && app.agents[0].prompts[&q].contains("Stance: agree"));
        turn(&mut app, ids[0], "Go at 10% off, not 15%.\nStance: disagree");
        let (q, _) = job_of(&app, ids[1]).expect("now beta");
        let p = app.agents[1].prompts[&q].clone();
        assert!(p.contains("Go at 10% off") && p.contains("[disagrees]"), "beta reads alpha first: {p}");
        turn(&mut app, ids[1], "10% works.\nStance: agree");
        let d = disc(&app, ci, note);
        assert_eq!((d.round, d.comments), (2, 2), "not everyone agreed: round two");
        turn(&mut app, ids[0], "Then 10%.\nStance: agree");
        turn(&mut app, ids[1], "Agreed.\nStance: agree");
        let d = disc(&app, ci, note);
        assert!(matches!(d.state, DiscussState::Summing(ref w) if w == "everyone agrees"), "{:?}", d.state);
        assert_eq!(d.tally(), "2 agree");
        // the summary goes under the discussion and it ends
        let n = app.channels[ci].board.iter().find(|n| n.id == note).unwrap().clone();
        assert_eq!(n.comments.iter().filter(|c| c.reply_to == Some(d.thread)).count(), 4);
        assert!(n.comments.iter().any(|c| c.stance == Some(Stance::Disagree) && c.by == names[0]), "stances kept on the comments");
        turn(&mut app, ids[0], "We agreed on 10% off. Next: set the listing.");
        let d = disc(&app, ci, note);
        assert_eq!(d.state, DiscussState::Ended("everyone agrees".into()));
        let n = app.channels[ci].board.iter().find(|n| n.id == note).unwrap();
        assert!(n.comments.last().unwrap().text.starts_with("**Summary.** We agreed"));
        assert!(app.comment_jobs.is_empty());
    }

    #[test]
    fn a_discussion_ends_when_the_rounds_run_out_and_the_note_owner_sums_it_up() {
        let (mut app, ci, ids, names, note) = setup();
        app.board_set_owner(ci, note, Some(names[2].clone())).unwrap();
        app.start_discussion(ci, note, &[ids[0], ids[1], ids[2]], 1).unwrap();
        turn(&mut app, ids[0], "Yes.\nStance: agree");
        turn(&mut app, ids[1], "Need the fee rate.\nStance: need info");
        turn(&mut app, ids[2], "No.\nStance: disagree");
        let d = disc(&app, ci, note);
        assert!(matches!(d.state, DiscussState::Summing(ref w) if w == "the rounds ran out"));
        assert!(job_of(&app, ids[2]).is_some_and(|(_, j)| j.discuss == 2), "the owner writes the summary");
        assert_eq!(d.tally(), "1 agree \u{b7} 1 disagree \u{b7} 1 need info");
    }

    #[test]
    fn a_discussion_stops_at_twelve_comments_and_on_stop() {
        let (mut app, ci, ids, _, note) = setup();
        app.start_discussion(ci, note, &[ids[0], ids[1]], 3).unwrap();
        if let Some(d) = app.discussion_mut(ci, note) {
            d.comments = DISCUSS_COMMENTS - 1;
        }
        turn(&mut app, ids[0], "One more point.\nStance: disagree");
        let d = disc(&app, ci, note);
        assert!(matches!(d.state, DiscussState::Summing(ref w) if w.contains("12 comments")), "{:?}", d.state);

        let (mut app, ci, ids, _, note) = setup();
        app.start_discussion(ci, note, &[ids[0], ids[1]], 2).unwrap();
        let (q, _) = job_of(&app, ids[0]).unwrap();
        app.stop_discussion(ci, note);
        assert_eq!(disc(&app, ci, note).state, DiscussState::Stopped);
        assert!(app.comment_jobs.is_empty() && !app.agents[0].queue.iter().any(|x| x.id == q), "its waiting turn {q} is cancelled: {:?} {:?}", app.comment_jobs.keys().collect::<Vec<_>>(), app.agents[0].queue.iter().map(|x| (x.id, x.state)).collect::<Vec<_>>());
        assert!(app.discussions_in(ci).is_empty());
        // a late answer from a stopped turn posts nothing
        let before = app.channels[ci].board.iter().find(|n| n.id == note).unwrap().comments.len();
        app.comment_job_end(q, None, Some("Late.\nStance: agree".into()));
        assert_eq!(app.channels[ci].board.iter().find(|n| n.id == note).unwrap().comments.len(), before);
    }

    #[test]
    fn an_echo_turn_is_dropped_and_a_failed_turn_is_skipped() {
        let (mut app, ci, ids, _, note) = setup();
        app.start_discussion(ci, note, &[ids[0], ids[1]], 1).unwrap();
        turn(&mut app, ids[0], "Ship it at 10%.\nStance: agree");
        turn(&mut app, ids[1], "Ship it at 10%.\nStance: agree");
        let d = disc(&app, ci, note);
        assert_eq!(d.comments, 1, "the echo isn't posted");
        let (mut app, ci, ids, _, note) = setup();
        app.start_discussion(ci, note, &[ids[0], ids[1]], 1).unwrap();
        let (q, _) = job_of(&app, ids[0]).unwrap();
        app.comment_job_end(q, Some("engine failed".into()), None);
        assert!(job_of(&app, ids[1]).is_some(), "the next takes its turn");
    }

    #[test]
    fn board_talk_off_or_quiet_hours_hold_wakes_and_discussions() {
        let (mut app, ci, ids, _, note) = setup();
        app.channels[ci].talk.off = true;
        assert!(app.start_discussion(ci, note, &[ids[0], ids[1]], 1).is_err());
        let c = app.board_comment_to(ci, note, "You", "@alpha price?", None).unwrap();
        let line = app.comment_wakes(ci, note, c, None, 1);
        assert!(line.contains("don't talk on this room's board") && app.comment_jobs.is_empty(), "{line}");

        let (mut app, ci, ids, _, note) = setup();
        let h = app.hour_now();
        app.channels[ci].talk.quiet = Some((h, (h + 1) % 24));
        // the person's own @mention still wakes; an agent's doesn't
        let c = app.board_comment_to(ci, note, "You", "@alpha price?", None).unwrap();
        assert!(!app.comment_wakes(ci, note, c, None, 1).contains("wasn't woken"));
        let c = app.board_comment_to(ci, note, "Alpha", "@beta margin?", None).unwrap();
        assert!(app.comment_wakes(ci, note, c, Some(ids[0]), 2).contains("quiet hours"));
        app.comment_jobs.clear();
        app.agents.iter_mut().for_each(|a| a.queue.clear());
        app.start_discussion(ci, note, &[ids[1], ids[2]], 1).unwrap();
        assert!(matches!(disc(&app, ci, note).state, DiscussState::Waiting(ref w) if w.contains("quiet hours")));
        assert!(app.comment_jobs.is_empty());
        app.channels[ci].talk.quiet = None;
        app.discuss_next(ci, note);
        assert!(job_of(&app, ids[1]).is_some(), "it goes on once the quiet hours are over");
        let s = TalkSettings { off: false, quiet: Some((22, 7)) };
        assert!(s.quiet_at(23) && s.quiet_at(3) && !s.quiet_at(12));
    }

    #[test]
    fn a_mention_wakes_that_agent_with_the_note_and_its_thread_and_the_answer_lands_as_a_reply() {
        let (mut app, ci, ids, names, note) = setup();
        let c1 = app.board_comment_to(ci, note, "You", "Who buys this?", None).unwrap();
        let c2 = app.board_comment_to(ci, note, "You", "@alpha what margin do we keep at 15% off?", Some(c1)).unwrap();
        let line = app.comment_wakes(ci, note, c2, None, 1);
        assert!(line.contains(&names[0]), "{line}");
        let _ = &names;
        let (qid, job) = job_of(&app, ids[0]).expect("alpha was woken");
        assert_eq!((job.depth, job.reply_to, job.by_agent), (1, c1, false), "a reply joins its thread");
        assert!(job_of(&app, ids[1]).is_none(), "only the one mentioned");
        let prompt = app.agents[0].prompts.get(&qid).cloned().unwrap();
        assert!(prompt.contains("mug + tote bundle") && prompt.contains("Who buys this?") && prompt.contains("what margin"), "{prompt}");
        assert!(!prompt.contains("The room's board"), "only the note, not the whole board");

        app.comment_job_end(qid, None, Some("About 38% after the discount.".into()));
        let n = app.channels[ci].board.iter().find(|n| n.id == note).unwrap();
        let last = n.comments.last().unwrap();
        assert_eq!((last.by.as_str(), last.reply_to), (names[0].as_str(), Some(c1)));
        assert!(app.comment_jobs.is_empty());
        // reading order keeps the thread together
        let order: Vec<u64> = crate::board::threaded(&n.comments).iter().map(|c| c.id).collect();
        assert_eq!(order, vec![c1, c2, last.id]);
    }

    #[test]
    fn an_answer_that_mentions_another_agent_passes_the_question_on_one_hop_further() {
        let (mut app, ci, ids, names, note) = setup();
        let c = app.board_comment_to(ci, note, "You", "@alpha is the tote in stock?", None).unwrap();
        app.comment_wakes(ci, note, c, None, 1);
        let (q, _) = job_of(&app, ids[0]).unwrap();
        app.comment_job_end(q, None, Some("Not sure. @beta, you track stock: how many totes are left?".into()));
        let (qb, jb) = job_of(&app, ids[1]).expect("beta was woken by alpha's answer");
        assert_eq!(jb.depth, 2);
        assert!(jb.by_agent, "an agent's comment limits the run's tools");
        running(&mut app, ids[1], qb);
        assert!(app.started_by_agent(ids[1]));
        assert_eq!(app.talk_depth(Some(ids[1])), 3);
        let _ = names;
    }

    #[test]
    fn nobody_wakes_themselves_everyone_wakes_nobody_and_long_chains_stop() {
        let (mut app, ci, ids, _, note) = setup();
        // alpha, in a run, comments mentioning itself
        let c = app.board_comment_to(ci, note, &app.agents[0].name.clone(), "@alpha note to self", None).unwrap();
        assert!(app.comment_wakes(ci, note, c, Some(ids[0]), 1).is_empty());
        assert!(app.comment_jobs.is_empty());
        let c = app.board_comment_to(ci, note, "You", "@everyone thoughts?", None).unwrap();
        let line = app.comment_wakes(ci, note, c, None, 1);
        assert!(line.contains("wakes nobody") && app.comment_jobs.is_empty(), "{line}");
        let c = app.board_comment_to(ci, note, "Beta", "@gamma your turn", None).unwrap();
        let line = app.comment_wakes(ci, note, c, Some(ids[1]), MAX_HOPS + 1);
        assert!(line.contains("passed") && app.comment_jobs.is_empty(), "{line}");
        // and one agent answers once per note at a time
        let c = app.board_comment_to(ci, note, "You", "@gamma one", None).unwrap();
        app.comment_wakes(ci, note, c, None, 1);
        let c = app.board_comment_to(ci, note, "You", "@gamma two", None).unwrap();
        let line = app.comment_wakes(ci, note, c, None, 1);
        assert!(line.contains("already answering"), "{line}");
        assert_eq!(app.comment_jobs.len(), 1);
    }

    #[test]
    fn agents_named_together_answer_one_after_another_each_reading_the_one_before() {
        let (mut app, ci, ids, names, note) = setup();
        let c = app.board_comment_to(ci, note, "You", "@alpha and @beta: price and margin?", None).unwrap();
        let line = app.comment_wakes(ci, note, c, None, 1);
        assert!(line.contains("one after another"), "{line}");
        let (qa, ja) = job_of(&app, ids[0]).unwrap();
        assert_eq!(ja.then, vec![ids[1]]);
        assert!(job_of(&app, ids[1]).is_none(), "beta waits its turn");
        assert_eq!(app.answering_on(ci, note).iter().map(|x| x.0.clone()).collect::<Vec<_>>(), vec![names[0].clone(), names[1].clone()]);
        app.comment_job_end(qa, None, Some("$24 is my price.".into()));
        let (qb, _) = job_of(&app, ids[1]).expect("now beta");
        let prompt = app.agents[1].prompts.get(&qb).cloned().unwrap();
        assert!(prompt.contains("$24 is my price"), "beta reads alpha's answer first");
    }

    #[test]
    fn an_answer_that_only_repeats_the_comment_before_it_is_dropped() {
        let (mut app, ci, ids, _, note) = setup();
        let c = app.board_comment_to(ci, note, "You", "@alpha Agreed: lead with the mug.", None).unwrap();
        app.comment_wakes(ci, note, c, None, 1);
        let (q, _) = job_of(&app, ids[0]).unwrap();
        app.comment_job_end(q, None, Some("agreed, lead with the mug".into()));
        assert_eq!(app.channels[ci].board[0].comments.len(), 1, "an echo adds nothing");
    }

    #[test]
    fn a_failed_or_cancelled_answer_posts_nothing_and_leaves_no_wake_behind() {
        let (mut app, ci, ids, _, note) = setup();
        let c = app.board_comment_to(ci, note, "You", "@alpha and @beta?", None).unwrap();
        app.comment_wakes(ci, note, c, None, 1);
        let (qa, _) = job_of(&app, ids[0]).unwrap();
        app.comment_job_end(qa, Some("The engine stopped".into()), None);
        // beta's job is taken out of its queue
        app.agents[1].queue.clear();
        app.tick_talk();
        assert!(app.comment_jobs.is_empty());
        assert_eq!(app.channels[ci].board[0].comments.len(), 1);
    }

    #[test]
    fn agents_see_each_notes_newest_comment_and_owners_hear_whats_new_once() {
        let (mut app, ci, _, names, note) = setup();
        app.board_set_owner(ci, note, Some(names[2].clone())).unwrap();
        app.board_comment_to(ci, note, &names[0], "Totes are back in stock on Friday.", None).unwrap();
        let brief = app.board_brief(ci, true);
        assert!(brief.contains("newest comment") && brief.contains("back in stock on Friday"), "{brief}");
        let news = app.owner_news(ci, &names[2]);
        assert!(news.contains("New on the notes you look after") && news.contains("Friday"), "{news}");
        assert!(app.owner_news(ci, &names[1]).is_empty(), "only the owner");
        app.mark_owner_seen(ci, &names[2]);
        assert!(app.owner_news(ci, &names[2]).is_empty(), "shown once");
        // its own comments are never news to it
        app.board_comment_to(ci, note, &names[2], "Thanks, noted.", None).unwrap();
        assert!(app.owner_news(ci, &names[2]).is_empty());
    }

    #[test]
    fn the_board_tool_takes_a_reply_and_wakes_who_it_mentions() {
        let (mut app, ci, ids, _, note) = setup();
        // alpha answering in the room
        let qid = app.enqueue_task_shown(ids[0], "room turn", "Room", false).unwrap();
        let cid = app.channels[ci].id;
        app.room_jobs.insert(qid, (cid, ids[0]));
        running(&mut app, ids[0], qid);
        let first = app.board_comment_to(ci, note, "You", "Price?", None).unwrap();
        let out = app.board_tool(ids[0], "board_comment", &serde_json::json!({"id": note, "text": "29, but @beta knows the costs", "reply_to": format!("c{first}")})).unwrap();
        assert!(out.contains("will answer"), "{out}");
        let n = &app.channels[ci].board[0];
        assert_eq!(n.comments.last().unwrap().reply_to, Some(first));
        let (_, jb) = job_of(&app, ids[1]).unwrap();
        assert_eq!(jb.depth, 1, "a room turn the person started counts from the start");
        let listed = app.board_tool(ids[0], "board_list", &serde_json::json!({})).unwrap();
        assert!(listed.contains(&format!("c{first} You: Price?")) && listed.contains("\u{21b3} c2"), "{listed}");
    }

    #[test]
    fn comments_saved_before_threads_get_numbers_in_order() {
        let (mut app, ci, _, _, note) = setup();
        let n = app.channels[ci].board.iter_mut().find(|n| n.id == note).unwrap();
        for t in ["one", "two"] {
            n.comments.push(crate::board::Comment { by: "You".into(), text: t.into(), at: "10:00".into(), id: 0, reply_to: None, stance: None });
        }
        let c = app.board_comment_to(ci, note, "You", "three", Some(2)).unwrap();
        let n = &app.channels[ci].board[0];
        assert_eq!(n.comments.iter().map(|c| c.id).collect::<Vec<_>>(), vec![1, 2, 3]);
        assert_eq!((c, n.comments[2].reply_to), (3, Some(2)));
    }

    // ---- the honest discussion: blind first, then they read each other

    fn blind_turn(app: &mut App, agent: u64, text: &str) {
        let (q, j) = job_of(app, agent).unwrap_or_else(|| panic!("no run for agent {agent}"));
        assert_eq!(j.discuss, 3, "a blind run");
        app.comment_job_end(q, None, Some(text.into()));
    }

    fn thread_texts(app: &App, ci: usize, note: u64) -> Vec<(String, String)> {
        let n = app.channels[ci].board.iter().find(|n| n.id == note).unwrap();
        let t = n.discussion.as_ref().unwrap().thread;
        n.comments.iter().filter(|c| c.reply_to == Some(t)).map(|c| (c.by.clone(), c.text.clone())).collect()
    }

    #[test]
    fn round_one_is_blind_and_shown_only_when_all_are_in() {
        let (mut app, ci, ids, names, note) = setup();
        app.start_honest_discussion(ci, note, &ids, 2, true).unwrap();
        // all three write at once, each from the note alone, each with a role
        let prompts: Vec<String> = ids.iter().map(|a| { let (q, _) = job_of(&app, *a).unwrap(); app.agents.iter().find(|x| x.id == *a).unwrap().prompts[&q].clone() }).collect();
        assert!(prompts[0].contains("Doubter") && prompts[1].contains("Practical one") && prompts[2].contains("Risk finder"));
        for p in &prompts {
            assert!(p.contains("blind") && p.contains("Sell a mug + tote bundle") && p.contains("Biggest risk:"), "{p}");
        }
        blind_turn(&mut app, ids[0], "Position: do it.\nReasons: SECRET-ALPHA margins are fine.\nBiggest risk: stock.\nStance: agree");
        blind_turn(&mut app, ids[1], "Position: wait.\nReasons: SECRET-BETA no data yet.\nBiggest risk: cost.\nStance: disagree");
        // nobody sees anything yet: no comment under the thread, and the one
        // still writing never got the others' words
        assert!(thread_texts(&app, ci, note).is_empty(), "held back until all are in");
        assert!(app.writing_blind(ids[2]) && !app.writing_blind(ids[0]));
        let (q, _) = job_of(&app, ids[2]).unwrap();
        let p3 = app.agents[2].prompts[&q].clone();
        assert!(!p3.contains("SECRET-ALPHA") && !p3.contains("SECRET-BETA"));
        blind_turn(&mut app, ids[2], "Position: test small.\nReasons: SECRET-GAMMA one shop first.\nBiggest risk: returns.\nStance: need info");
        let shown = thread_texts(&app, ci, note);
        assert_eq!(shown.len(), 3, "{shown:?}");
        assert!(shown[0].1.contains("Blind view, as the Doubter") && shown[0].0 == names[0]);
        let d = disc(&app, ci, note);
        assert!(d.blind_done && d.round == 2 && !app.writing_blind(ids[2]));
        // round 2: turn by turn, reading everyone's blind view, saying what changed
        let (q, j) = job_of(&app, ids[0]).unwrap();
        assert_eq!(j.discuss, 1);
        let p = app.agents[0].prompts[&q].clone();
        assert!(p.contains("SECRET-BETA") && p.contains("SECRET-GAMMA") && p.contains("what changed your mind"), "{p}");
    }

    #[test]
    fn a_blind_answer_that_fails_or_times_out_is_shown_and_the_rest_go_on() {
        let (mut app, ci, ids, names, note) = setup();
        app.start_honest_discussion(ci, note, &ids, 2, false).unwrap();
        let (q, _) = job_of(&app, ids[0]).unwrap();
        app.comment_job_end(q, Some("API error".into()), None);
        blind_turn(&mut app, ids[1], "Position: yes.\nReasons: why not.\nBiggest risk: none.\nStance: agree");
        // the third takes too long
        for n in app.channels[ci].board.iter_mut() {
            if let Some(d) = n.discussion.as_mut() {
                d.blind_since = 1;
            }
        }
        app.time_out_blind(ci, note);
        let shown = thread_texts(&app, ci, note);
        assert!(shown.iter().any(|(by, t)| by == "Rookery" && t.contains(&names[0]) && t.contains("couldn't answer")), "{shown:?}");
        assert!(shown.iter().any(|(by, t)| by == "Rookery" && t.contains(&names[2]) && t.contains("timed out")), "{shown:?}");
        assert!(shown.iter().any(|(by, _)| by == &names[1]));
        assert!(job_of(&app, ids[2]).is_none() || job_of(&app, ids[2]).unwrap().1.discuss != 3, "the late run is let go");
        assert!(!roles_by_default(2) && roles_by_default(3));
    }

    #[test]
    fn stop_ends_a_blind_round_and_its_runs() {
        let (mut app, ci, ids, _, note) = setup();
        app.start_honest_discussion(ci, note, &ids, 2, true).unwrap();
        app.stop_discussion(ci, note);
        assert_eq!(disc(&app, ci, note).state, DiscussState::Stopped);
        assert!(app.comment_jobs.is_empty());
        assert!(ids.iter().all(|a| !app.writing_blind(*a)));
    }

    #[test]
    fn a_blind_round_where_nobody_answers_ends_without_a_summary() {
        let (mut app, ci, ids, _, note) = setup();
        app.start_honest_discussion(ci, note, &ids, 2, false).unwrap();
        for a in &ids {
            let (q, _) = job_of(&app, *a).unwrap();
            app.comment_job_end(q, Some("Claude Code is signed out.".into()), Some("Not logged in".into()));
        }
        assert_eq!(disc(&app, ci, note).state, DiscussState::Ended("nobody could answer".into()));
        assert!(app.comment_jobs.is_empty(), "no summary run");
        assert!(!thread_texts(&app, ci, note).iter().any(|(_, t)| t.contains("Summary") || t.contains("Not logged in")));
    }

    #[test]
    fn the_summary_keeps_every_dissent_and_invents_none() {
        let dis = vec![("Beta Bird".to_string(), "**Blind view.**\nPosition: wait. We have no data.".to_string())];
        let s = honest_summary("Where they agree: a bundle is worth trying.\nStrongest disagreement: none.\nRecommendation: go.", &dis);
        assert!(s.contains("Strongest disagreement: Beta Bird: Position: wait.") && !s.contains("disagreement: none"), "{s}");
        let left_out = honest_summary("Where they agree: go.\nStrongest disagreement: Alpha has doubts.", &dis);
        assert!(left_out.contains("Also disagreeing: Beta Bird"), "{left_out}");
        let named = honest_summary("Strongest disagreement: Beta holds that we lack data.", &dis);
        assert!(!named.contains("Also disagreeing"), "already named: {named}");
        let invented = honest_summary("Where they agree: go.\nStrongest disagreement: Alpha worries about stock.\nRecommendation: go.", &[]);
        assert!(invented.contains("Strongest disagreement: none.") && !invented.contains("Alpha worries"), "{invented}");
        let fine = honest_summary("Strongest disagreement: none; nobody disagreed.", &[]);
        assert_eq!(fine, "Strongest disagreement: none; nobody disagreed.");
    }

    #[test]
    fn a_dissenter_left_out_of_the_summary_is_added_back() {
        let (mut app, ci, ids, names, note) = setup();
        app.start_honest_discussion(ci, note, &ids[..2], 1, false).unwrap();
        blind_turn(&mut app, ids[0], "Position: do it.\nReasons: margins.\nBiggest risk: stock.\nStance: agree");
        blind_turn(&mut app, ids[1], "Position: don't.\nReasons: the tote supplier is unreliable.\nBiggest risk: late orders.\nStance: disagree");
        // one round only: the summary comes next, and its writer leaves the dissent out
        let (q, j) = app.comment_jobs.iter().find(|(_, j)| j.discuss == 2).map(|(q, j)| (*q, j.clone())).expect("a summary run");
        let p = app.agents.iter().find(|a| a.id == j.agent).unwrap().prompts[&q].clone();
        assert!(p.contains("Strongest disagreement") && p.contains(&names[1]), "{p}");
        app.comment_job_end(q, None, Some("Where they agree: everyone likes it.\nStrongest disagreement: none.\nRecommendation: go.\nYou decide: when.".into()));
        let shown = thread_texts(&app, ci, note);
        let sum = &shown.last().unwrap().1;
        assert!(sum.starts_with("**Summary.**") && sum.contains(&format!("Strongest disagreement: {}: the tote supplier is unreliable.", names[1])) && !sum.contains("disagreement: none"), "{sum}");
    }
}
