// Rookery — what agents remember.
//
// Each agent keeps facts between conversations; a room can keep its own.
// A fact is either pinned (always in the agent's brief, within a budget) or
// searchable (found with `recall`). Agents add, correct and forget facts
// with Rookery's tools, but what they change during a run is held and only
// kept when the run ends well. Every N turns a cheap background review reads
// the conversation and tidies the memory; the person can undo it.
//
// Facts the person wrote or pinned are theirs: agents and the review never
// change them. Text that looks like a key, token or password is refused.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::{App, MsgKind, MsgPart, Speaker};

/// Facts one agent (or room) can keep.
pub const MAX_MEMORIES: usize = 200;
pub const MAX_FACT: usize = 600;
/// Pinned facts go into every brief, up to this many characters.
pub const PIN_BUDGET: usize = 2_000;
/// Facts the review reads, at most.
const REVIEW_FACTS: usize = 12_000;
/// Conversation the review reads, at most (the newest part).
const REVIEW_TALK: usize = 16_000;
/// recall answers with at most this many facts.
const RECALL_MAX: usize = 40;
/// How often the background review may run: every N turns of the agent's own chat.
pub const REVIEW_CHOICES: [u32; 4] = [0, 10, 20, 40];
pub const REVIEW_DEFAULT: u32 = 20;
/// The cheap models a review runs on.
pub const REVIEW_CLAUDE_MODEL: &str = "haiku";
/// Codex's most affordable model in its catalog (`codex debug models`, 2026-12-15).
pub const REVIEW_CODEX_MODEL: &str = "gpt-6-luna";

fn yes() -> bool {
    true
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum By {
    Person,
    #[default]
    Agent,
    Review,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    pub id: u64,
    pub text: String,
    pub added: String,
    /// Always in the brief (true), or found with recall (false).
    #[serde(default = "yes")]
    pub pinned: bool,
    #[serde(default)]
    pub by: By,
    /// The person pinned it: agents and the review leave it alone.
    #[serde(default)]
    pub person_pinned: bool,
}

impl Memory {
    /// The person wrote it or pinned it, so only the person changes it.
    pub fn locked(&self) -> bool {
        self.by == By::Person || self.person_pinned
    }
    fn line(&self) -> String {
        format!("#{} {}", self.id, self.text)
    }
}

/// Whose memory: an agent's own, or a room's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Owner {
    Agent(u64),
    Room(u64),
}

/// One change to a memory, as a tool, the review or the person asks for it.
#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Add { text: String, pinned: bool },
    /// `text` None keeps the text (a pin change only).
    Update { id: u64, text: Option<String>, pinned: Option<bool> },
    Forget { id: u64 },
}

/// What one change did, so it can be undone exactly.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub before: Option<Memory>,
    pub after: Option<Memory>,
}

/// The review's changes, shown as one row in the agent's chat.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReviewPart {
    pub changes: Vec<Change>,
    pub undone: bool,
}

impl ReviewPart {
    pub fn summary(&self) -> String {
        let add = self.changes.iter().filter(|c| c.before.is_none()).count();
        let upd = self.changes.iter().filter(|c| c.before.is_some() && c.after.is_some()).count();
        let gone = self.changes.iter().filter(|c| c.after.is_none()).count();
        format!("Memory updated: +{add}, ~{upd}, \u{2212}{gone}")
    }
}

/// A background review in flight.
pub struct Review {
    pub agent: u64,
    run: crate::engines::Run,
    text: String,
    /// The facts it read, by id, as they were then.
    seen: HashMap<u64, String>,
    /// The newest chat message it read.
    upto: u64,
    manual: bool,
}

/// What the review must answer.
#[derive(Debug, Default, Deserialize)]
struct Plan {
    #[serde(default)]
    add: Vec<PlanAdd>,
    #[serde(default)]
    update: Vec<PlanUpdate>,
    #[serde(default)]
    forget: Vec<u64>,
}

#[derive(Debug, Deserialize)]
struct PlanAdd {
    text: String,
    #[serde(default)]
    pinned: bool,
}

#[derive(Debug, Deserialize)]
struct PlanUpdate {
    id: u64,
    text: String,
}

// ---------------------------------------------------------------- secrets

/// Why this text looks like a secret, if it does.
pub fn secret_kind(text: &str) -> Option<&'static str> {
    if text.contains("-----BEGIN") && text.contains("PRIVATE KEY") {
        return Some("a private key");
    }
    if password_value(text).is_some() {
        return Some("a password");
    }
    if text.split(|c: char| c.is_whitespace() || "\"'`,;()[]{}<>=:".contains(c)).any(token_like) {
        return Some("an API key or token");
    }
    None
}

const TOKEN_PREFIXES: &[&str] = &[
    "sk-", "sk_live_", "sk_test_", "rk_live_", "ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_", "xoxb-", "xoxp-", "xoxa-", "xoxs-", "glpat-", "AIza", "AKIA", "ASIA",
    "hf_", "pypi-", "npm_", "shpat_", "SG.",
];

fn token_like(tok: &str) -> bool {
    let t = tok.trim_matches(|c: char| !c.is_alphanumeric());
    if t.len() < 20 {
        return false;
    }
    if TOKEN_PREFIXES.iter().any(|p| t.starts_with(p)) {
        return true;
    }
    // A JSON web token: three base64 parts.
    if t.starts_with("eyJ") && t.matches('.').count() == 2 {
        return true;
    }
    // A long random-looking string: letters and digits mixed, no path or
    // URL. Pure hex (a commit or a checksum) is fine.
    if t.len() >= 32 && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        let hex = t.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
        let digits = t.chars().filter(|c| c.is_ascii_digit()).count();
        let upper = t.chars().filter(|c| c.is_ascii_uppercase()).count();
        let lower = t.chars().filter(|c| c.is_ascii_lowercase()).count();
        let words = t.split(['-', '_']).filter(|w| w.len() >= 3 && w.chars().all(|c| c.is_ascii_lowercase())).count();
        return !hex && digits >= 3 && upper >= 3 && lower >= 3 && words < 3;
    }
    false
}

/// "password: hunter2", "pwd=…", "the password is …": the value's position.
fn password_value(text: &str) -> Option<(usize, usize)> {
    // ASCII lower-casing keeps every byte where it was, so a position found
    // here is a safe place to cut `text` (full lower-casing changes the
    // length of letters like "İ"; the words looked for are plain ASCII)
    let lower = text.to_ascii_lowercase();
    for word in ["password", "passwd", "passcode", "pwd", "passphrase"] {
        let mut from = 0;
        while let Some(i) = lower[from..].find(word) {
            let after = from + i + word.len();
            let rest = &lower[after..];
            let skip = rest.len() - rest.trim_start().len();
            let rest2 = &rest[skip..];
            let sep = if rest2.starts_with(':') || rest2.starts_with('=') {
                1
            } else if rest2.starts_with("is ") {
                3
            } else {
                from = after;
                continue;
            };
            let start = after + skip + sep;
            let tail = &text[start..];
            let lead = tail.len() - tail.trim_start().len();
            let value: String = tail.trim_start().chars().take_while(|c| !c.is_whitespace()).collect();
            let v = value.trim_matches(|c: char| "\"'`.,;".contains(c));
            // "password is stored in 1Password" is a fact, not a password.
            let plain = ["stored", "kept", "in", "managed", "saved", "the", "a", "set", "required", "needed", "changed", "reset"];
            if v.len() >= 4 && !plain.contains(&v.to_lowercase().as_str()) {
                return Some((start + lead, start + lead + value.len()));
            }
            from = after;
        }
    }
    None
}

/// The text with anything that looks like a secret replaced.
pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let mut l = line.to_string();
        if l.contains("PRIVATE KEY") || l.contains("-----BEGIN") {
            l = "[redacted]".into();
        }
        while let Some((a, b)) = password_value(&l) {
            l.replace_range(a..b, "[redacted]");
            if password_value(&l).is_some_and(|(x, _)| x == a) {
                break;
            }
        }
        let parts: Vec<String> = l
            .split(' ')
            .map(|w| if w.split(|c: char| "\"'`,;()[]{}<>=:".contains(c)).any(token_like) { "[redacted]".to_string() } else { w.to_string() })
            .collect();
        out.push_str(&parts.join(" "));
        out.push('\n');
    }
    out.trim_end_matches('\n').to_string()
}

/// A fact as it may be stored: trimmed, not empty, not too long, no secret.
pub fn check_fact(text: &str) -> Result<String, String> {
    let t = text.trim();
    if t.is_empty() {
        return Err("Give the fact to remember.".into());
    }
    if t.chars().count() > MAX_FACT {
        return Err(format!("Keep one fact under {MAX_FACT} characters; split longer notes."));
    }
    if let Some(kind) = secret_kind(t) {
        return Err(format!("That looks like {kind}. Secrets never go in memory, which is saved as plain text; keep them in the Keychain or a password manager."));
    }
    Ok(t.to_string())
}

// ---------------------------------------------------------------- lists

fn pinned_chars(list: &[Memory]) -> usize {
    list.iter().filter(|m| m.pinned).map(|m| m.line().len() + 1).sum()
}

/// Words worth matching on: lowercase, three letters or more (or digits).
fn words(text: &str) -> Vec<String> {
    let mut w: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .map(|w| w.to_lowercase())
        .filter(|w| w.chars().count() >= 3 || (!w.is_empty() && w.chars().all(|c| c.is_ascii_digit())))
        .collect();
    w.sort();
    w.dedup();
    w
}

/// Facts ranked by the words they share with the query, then newest first.
/// An empty query lists everything, newest first.
pub fn ranked<'a>(list: &'a [Memory], query: &str) -> Vec<&'a Memory> {
    rank(list, query, false)
}

/// Like `ranked`, but facts that share no word still come last (for the
/// review, which reads as many as fit).
fn rank<'a>(list: &'a [Memory], query: &str, keep_all: bool) -> Vec<&'a Memory> {
    let q = words(query);
    let mut hits: Vec<(usize, &Memory)> = list
        .iter()
        .map(|m| {
            let mw = words(&m.text);
            // "deploy" finds "deploys", "friday" finds "Fridays".
            (q.iter().filter(|w| mw.iter().any(|f| f.contains(w.as_str()))).count(), m)
        })
        .filter(|(n, _)| keep_all || q.is_empty() || *n > 0)
        .collect();
    hits.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.id.cmp(&a.1.id)));
    hits.into_iter().map(|(_, m)| m).collect()
}

/// Pinned facts that fit the brief, newest kept first, shown oldest first;
/// and how many pinned ones didn't fit.
pub fn pinned_in_brief(list: &[Memory]) -> (Vec<&Memory>, usize) {
    let mut used = 0;
    let mut kept: Vec<&Memory> = Vec::new();
    let mut left = 0;
    for m in list.iter().rev().filter(|m| m.pinned) {
        let n = m.line().len() + 1;
        if used + n > PIN_BUDGET {
            left += 1;
            continue;
        }
        used += n;
        kept.push(m);
    }
    kept.reverse();
    (kept, left)
}

/// Older saves had no pins: keep the newest facts pinned while they fit the
/// budget, and make the rest searchable.
pub fn settle_old_pins(list: &mut [Memory]) {
    let mut used = 0;
    for m in list.iter_mut().rev() {
        let n = m.line().len() + 1;
        m.pinned = used + n <= PIN_BUDGET;
        if m.pinned {
            used += n;
        }
    }
}

/// Apply one change to a list. `by` says who asks; only the person may
/// change what the person wrote or pinned. Returns what it did, for undo,
/// and a sentence for whoever asked.
pub fn apply(list: &mut Vec<Memory>, seq: &mut u64, op: &Op, by: By, time: &str) -> Result<(Change, String), String> {
    let mine = by == By::Person;
    match op {
        Op::Add { text, pinned } => {
            let text = check_fact(text)?;
            if let Some(m) = list.iter().find(|m| m.text.eq_ignore_ascii_case(&text)) {
                return Err(format!("Already remembered as #{}.", m.id));
            }
            if list.len() >= MAX_MEMORIES {
                return Err(format!("This memory is full ({MAX_MEMORIES} facts). Forget something first."));
            }
            let id = (*seq).max(list.iter().map(|m| m.id).max().unwrap_or(0)) + 1;
            *seq = id;
            let line = format!("#{id} {text}").len() + 1;
            let fits = pinned_chars(list) + line <= PIN_BUDGET;
            let pin = *pinned && (fits || mine);
            let m = Memory { id, text, added: time.to_string(), pinned: pin, by, person_pinned: pin && mine };
            list.push(m.clone());
            let note = match (pinned, pin) {
                (true, false) => format!("Remembered as #{id}, searchable: pinned facts are full ({PIN_BUDGET} characters). Unpin one to pin this."),
                (_, true) => format!("Remembered as #{id}, pinned."),
                _ => format!("Remembered as #{id}."),
            };
            Ok((Change { before: None, after: Some(m) }, note))
        }
        Op::Update { id, text, pinned } => {
            let Some(i) = list.iter().position(|m| m.id == *id) else { return Err(format!("There's no memory #{id}.")) };
            if list[i].locked() && !mine {
                return Err(format!("#{id} was written or pinned by the person, so only they can change it. Tell them what's wrong instead."));
            }
            let before = list[i].clone();
            let mut after = before.clone();
            if let Some(t) = text {
                let t = check_fact(t)?;
                if let Some(o) = list.iter().find(|m| m.id != *id && m.text.eq_ignore_ascii_case(&t)) {
                    return Err(format!("That's already #{}; forget #{id} instead.", o.id));
                }
                after.text = t;
                after.by = by;
            }
            if let Some(p) = pinned {
                if *p && !before.pinned && !mine {
                    let others: usize = list.iter().filter(|m| m.pinned && m.id != *id).map(|m| m.line().len() + 1).sum();
                    if others + after.line().len() + 1 > PIN_BUDGET {
                        return Err(format!("Pinned facts are full ({PIN_BUDGET} characters). Unpin one first."));
                    }
                }
                after.pinned = *p;
                if mine {
                    after.person_pinned = *p;
                }
            }
            if after == before {
                return Ok((Change { before: Some(before), after: Some(after) }, format!("#{id} is already like that.")));
            }
            list[i] = after.clone();
            Ok((Change { before: Some(before), after: Some(after) }, format!("Updated #{id}.")))
        }
        Op::Forget { id } => {
            let Some(i) = list.iter().position(|m| m.id == *id) else { return Err(format!("There's no memory #{id}.")) };
            if list[i].locked() && !mine {
                return Err(format!("#{id} was written or pinned by the person, so only they can remove it."));
            }
            let before = list.remove(i);
            Ok((Change { before: Some(before), after: None }, format!("Forgot #{id}.")))
        }
    }
}

/// Put things back exactly as they were before these changes.
pub fn undo(list: &mut Vec<Memory>, changes: &[Change]) {
    for c in changes.iter().rev() {
        match (&c.before, &c.after) {
            (None, Some(a)) => list.retain(|m| m.id != a.id),
            (Some(b), _) => {
                match list.iter().position(|m| m.id == b.id) {
                    Some(i) => list[i] = b.clone(),
                    None => {
                        let at = list.iter().position(|m| m.id > b.id).unwrap_or(list.len());
                        list.insert(at, b.clone());
                    }
                }
            }
            (None, None) => {}
        }
    }
}

/// The memory part of a brief: pinned facts in full, the rest by count.
pub fn brief_section(list: &[Memory], whose: &str) -> String {
    let mut b = String::new();
    let (pins, left) = pinned_in_brief(list);
    if !pins.is_empty() {
        b.push_str(&format!("{whose} pinned facts (always true unless you learn otherwise):\n"));
        for m in pins {
            b.push_str(&m.line());
            b.push('\n');
        }
    }
    let searchable = list.iter().filter(|m| !m.pinned).count() + left;
    if searchable > 0 {
        b.push_str(&format!("{whose} memory also holds {searchable} searchable fact{} not shown here: use recall with a few words to find them.\n", if searchable == 1 { "" } else { "s" }));
    }
    b
}

// ---------------------------------------------------------------- the app

impl App {
    pub fn memories(&self, o: Owner) -> Option<&Vec<Memory>> {
        match o {
            Owner::Agent(id) => self.agent_by_id(id).map(|a| &a.memories),
            Owner::Room(cid) => self.channels.iter().find(|c| c.id == cid).map(|c| &c.memories),
        }
    }

    fn memories_mut(&mut self, o: Owner) -> Option<(&mut Vec<Memory>, &mut u64)> {
        match o {
            Owner::Agent(id) => self.agents.iter_mut().find(|a| a.id == id).map(|a| (&mut a.memories, &mut a.memory_seq)),
            Owner::Room(cid) => self.channels.iter_mut().find(|c| c.id == cid).map(|c| (&mut c.memories, &mut c.memory_seq)),
        }
    }

    /// Change a memory now. Used by the person (from the Memory lists), by
    /// the review, and by tools outside a run.
    pub fn change_memory(&mut self, o: Owner, op: &Op, by: By) -> Result<(Change, String), String> {
        let time = self.now_label();
        let (list, seq) = self.memories_mut(o).ok_or("That memory is gone.")?;
        apply(list, seq, op, by, &time)
    }

    /// Where an agent's remember/recall go right now: its room's memory when
    /// it works in a room that keeps one, else its own.
    pub fn memory_owner(&self, agent_id: u64) -> Owner {
        match self.job_room(agent_id) {
            Some(cid) if self.channels.iter().any(|c| c.id == cid && c.keep_memory) => Owner::Room(cid),
            _ => Owner::Agent(agent_id),
        }
    }

    /// `remember`, `forget` and pin changes from an agent's tools. During a
    /// run they are checked now and kept only when the run ends well.
    pub fn memory_tool(&mut self, agent_id: u64, op: Op) -> Result<String, String> {
        let owner = self.memory_owner(agent_id);
        if !self.runs.contains_key(&agent_id) {
            return self.change_memory(owner, &op, By::Agent).map(|(_, note)| note);
        }
        // Try it on a copy with the run's earlier changes, so mistakes show now.
        let time = self.now_label();
        let held: Vec<(Owner, Op)> = self.memory_pending.get(&agent_id).cloned().unwrap_or_default();
        let (mut list, mut seq) = match self.memories(owner) {
            Some(l) => (l.clone(), self.memory_seq_of(owner)),
            None => return Err("That memory is gone.".into()),
        };
        for (o, p) in held.iter().filter(|(o, _)| *o == owner) {
            let _ = (o, apply(&mut list, &mut seq, p, By::Agent, &time));
        }
        let (_, note) = apply(&mut list, &mut seq, &op, By::Agent, &time)?;
        self.memory_pending.entry(agent_id).or_default().push((owner, op));
        Ok(format!("{note} (Kept once this turn ends well; dropped if it's stopped or fails.)"))
    }

    fn memory_seq_of(&self, o: Owner) -> u64 {
        match o {
            Owner::Agent(id) => self.agent_by_id(id).map(|a| a.memory_seq).unwrap_or(0),
            Owner::Room(cid) => self.channels.iter().find(|c| c.id == cid).map(|c| c.memory_seq).unwrap_or(0),
        }
    }

    /// The run ended well: keep what it changed (each change checked again).
    pub fn commit_memory(&mut self, agent_id: u64) {
        for (o, op) in self.memory_pending.remove(&agent_id).unwrap_or_default() {
            let _ = self.change_memory(o, &op, By::Agent);
        }
    }

    /// The run was stopped or failed: forget what it changed.
    pub fn drop_memory(&mut self, agent_id: u64) {
        self.memory_pending.remove(&agent_id);
    }

    pub fn remember(&mut self, agent_id: u64, fact: &str) -> Result<String, String> {
        self.memory_tool(agent_id, Op::Add { text: fact.to_string(), pinned: false })
    }

    pub fn forget(&mut self, agent_id: u64, id: u64) -> Result<String, String> {
        self.memory_tool(agent_id, Op::Forget { id })
    }

    /// The `remember` tool: a new fact, or with `id` a correction in place;
    /// `pinned` pins or unpins.
    pub fn remember_tool(&mut self, agent_id: u64, args: &Value) -> Result<String, String> {
        let fact = args.get("fact").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
        let id = args.get("id").and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|t| t.trim().trim_start_matches('#').parse().ok())));
        let pinned = args.get("pinned").and_then(Value::as_bool);
        match (id, fact) {
            (Some(id), text) => {
                if text.is_none() && pinned.is_none() {
                    return Err("Give the new text in fact, or pinned true/false.".into());
                }
                self.memory_tool(agent_id, Op::Update { id, text, pinned })
            }
            (None, Some(text)) => self.memory_tool(agent_id, Op::Add { text, pinned: pinned.unwrap_or(false) }),
            (None, None) => Err("Give the fact to remember.".into()),
        }
    }

    /// `recall`: the best matches first, newest first among equals.
    pub fn recall(&self, agent_id: u64, query: &str) -> String {
        let owner = self.memory_owner(agent_id);
        let mut out: Vec<String> = Vec::new();
        let mut total = 0;
        let mut sources: Vec<(Owner, &str)> = vec![(owner, "")];
        if let Owner::Room(_) = owner {
            sources = vec![(owner, "room "), (Owner::Agent(agent_id), "")];
        }
        for (o, tag) in sources {
            let Some(list) = self.memories(o) else { continue };
            total += list.len();
            for m in ranked(list, query) {
                if out.len() >= RECALL_MAX {
                    break;
                }
                let mark = if m.pinned { " (pinned)" } else { "" };
                out.push(format!("{tag}#{} {}{mark}", m.id, m.text));
            }
        }
        if total == 0 {
            return "You don't remember anything yet.".into();
        }
        if out.is_empty() {
            return format!("Nothing in memory matches \"{query}\". Try other words, or recall with no query to list everything.");
        }
        out.join("\n")
    }

    /// Pinned facts that don't fit the brief, for the warning in a list.
    pub fn pins_over_budget(&self, o: Owner) -> usize {
        self.memories(o).map(|l| pinned_in_brief(l).1).unwrap_or(0)
    }

    // ------------------------------------------------------------ review

    /// A turn of the agent's own chat ended well: count it, and review the
    /// memory when it's time.
    pub fn count_turn_for_review(&mut self, agent_id: u64) {
        let every = self.review_every;
        let Some(a) = self.agents.iter_mut().find(|a| a.id == agent_id) else { return };
        a.review_turns += 1;
        let _ = every;
        if self.review_due(agent_id) {
            if let Err(e) = self.start_review(agent_id, false) {
                self.log_line(format!("Memory review not started: {e}"));
            }
        }
    }

    /// Start a background review of one agent's memory. Only one runs at a time.
    pub fn start_review(&mut self, agent_id: u64, manual: bool) -> Result<(), String> {
        if self.review.is_some() {
            return Err("Another memory review is running. Try again in a moment.".into());
        }
        let (prompt, seen, upto) = match self.review_prompt(agent_id) {
            Ok(p) => p,
            Err(e) => {
                if let Some(a) = self.agents.iter_mut().find(|a| a.id == agent_id) {
                    a.review_turns = 0;
                }
                return Err(e);
            }
        };
        let a = self.agent_by_id(agent_id).ok_or("That agent was deleted.")?;
        let (spec, parser) = self.review_spec(a, prompt)?;
        let run = crate::engines::start(spec, parser);
        self.review = Some(Review { agent: agent_id, run, text: String::new(), seen, upto, manual });
        Ok(())
    }

    /// What the review reads: the agent's role, its facts (every pinned one,
    /// then the searchable ones closest to the talk, within 12,000
    /// characters) and its chat since the last review, with secrets taken out.
    /// Also the facts as read, and the newest message id read.
    pub(crate) fn review_prompt(&self, agent_id: u64) -> Result<(String, HashMap<u64, String>, u64), String> {
        let Some(a) = self.agent_by_id(agent_id) else { return Err("That agent was deleted.".into()) };
        let since = a.reviewed_upto;
        // the open conversation, and what was said in others since then
        let mut said: Vec<&crate::model::Message> = a.convos.iter().flat_map(|c| c.messages.iter()).chain(a.messages.iter()).filter(|m| m.id > since).collect();
        said.sort_by_key(|m| m.id);
        let upto = said.last().map_or(since, |m| m.id);
        let talk: Vec<String> = said
            .into_iter()
            .filter(|m| matches!(m.kind, MsgKind::Text | MsgKind::Relay))
            .map(|m| {
                let who = match m.speaker {
                    Speaker::Me => "You".to_string(),
                    Speaker::Agent => a.name.clone(),
                    _ => m.who.clone(),
                };
                format!("{who}: {}", m.text.trim())
            })
            .collect();
        if talk.is_empty() {
            return Err("Nothing new to review since last time.".into());
        }
        // The newest part of the conversation, within the budget.
        let mut used = 0;
        let mut lines: Vec<&String> = Vec::new();
        for l in talk.iter().rev() {
            if used + l.len() > REVIEW_TALK && !lines.is_empty() {
                break;
            }
            used += l.len() + 1;
            lines.push(l);
        }
        lines.reverse();
        let convo: String = lines.iter().map(|l| l.as_str()).collect::<Vec<_>>().join("\n");
        let convo: String = convo.chars().take(REVIEW_TALK).collect();
        // Every pinned fact, then the searchable ones closest to the talk.
        let mut facts: Vec<&crate::memory::Memory> = a.memories.iter().filter(|m| m.pinned).collect();
        let mut chars: usize = facts.iter().map(|m| m.line().len() + 12).sum();
        let searchable: Vec<Memory> = a.memories.iter().filter(|m| !m.pinned).cloned().collect();
        for m in rank(&searchable, &convo, true).iter().filter_map(|r| a.memories.iter().find(|m| m.id == r.id)) {
            if chars + m.line().len() + 12 > REVIEW_FACTS {
                break;
            }
            chars += m.line().len() + 12;
            facts.push(m);
        }
        facts.sort_by_key(|m| m.id);
        let seen: HashMap<u64, String> = facts.iter().map(|m| (m.id, m.text.clone())).collect();
        let fact_lines: Vec<String> = facts
            .iter()
            .map(|m| {
                let mut tags = Vec::new();
                if m.pinned {
                    tags.push("pinned");
                }
                if m.locked() {
                    tags.push("person");
                }
                let tag = if tags.is_empty() { String::new() } else { format!(" ({})", tags.join(", ")) };
                format!("#{}{tag} {}", m.id, m.text)
            })
            .collect();
        let prompt = redact(&format!(
            "You keep the long-term memory of {name}, an AI agent in Rookery. Its role: {role}.\n\
Below are the facts it remembers and its conversation since the last review. Decide what to change so the memory stays true, useful and short:\n\
- add lasting facts worth knowing next time: the person's preferences and decisions, names, where things live, how things are done. Not one-off task details, and never secrets.\n\
- update a fact the conversation shows is wrong or out of date, keeping its id. Prefer updating over adding a near-duplicate.\n\
- forget facts that are wrong or no longer useful.\n\
Pin a new fact only if the agent should always have it in mind. Facts marked (person) belong to the person: never update or forget them.\n\
Make few changes; none at all is a fine answer.\n\
Answer with JSON only, no other text, in exactly this shape:\n\
{{\"add\":[{{\"text\":\"...\",\"pinned\":false}}],\"update\":[{{\"id\":1,\"text\":\"...\"}}],\"forget\":[2]}}\n\n\
Facts:\n{facts}\n\nConversation:\n{convo}\n",
            name = a.name,
            role = a.role,
            facts = if fact_lines.is_empty() { "(none yet)".to_string() } else { fact_lines.join("\n") },
        ));
        Ok((prompt, seen, upto))
    }

    /// The cheap, tool-less call for a review on the agent's own provider.
    pub(crate) fn review_spec(&self, a: &crate::model::Agent, prompt: String) -> Result<(crate::engines::RunSpec, Box<dyn crate::engines::LineParser>), String> {
        use crate::providers::Provider;
        let cwd = std::env::temp_dir().join("rookery-review");
        let _ = std::fs::create_dir_all(&cwd);
        let claude = |model: Option<&str>| {
            let mut spec = crate::engines::claude::spec(&prompt, crate::model::Permission::Ask, None, &[], cwd.clone());
            let mut args: Vec<String> = vec!["-p", "--output-format", "stream-json", "--verbose", "--tools", "", "--strict-mcp-config", "--setting-sources", "user", "--no-session-persistence", "--permission-mode", "default", "--permission-prompts", "none"]
                .into_iter()
                .map(String::from)
                .collect();
            if let Some(m) = model {
                args.push("--model".into());
                args.push(m.into());
            }
            spec.args = args;
            spec.timeout = std::time::Duration::from_secs(180);
            spec.display = format!("{} (memory review)", spec.display);
            spec
        };
        let parser = || -> Box<dyn crate::engines::LineParser> { Box::new(crate::engines::claude::Parser::new()) };
        match a.provider {
            Provider::Claude => Ok((claude(Some(REVIEW_CLAUDE_MODEL)), parser())),
            Provider::Codex => {
                let mut spec = crate::engines::codex::spec(&prompt, crate::model::Permission::Ask, None, &[], cwd.clone());
                spec.args.insert(1, "-m".into());
                spec.args.insert(2, REVIEW_CODEX_MODEL.into());
                spec.timeout = std::time::Duration::from_secs(180);
                Ok((spec, Box::new(crate::engines::codex::Parser::new())))
            }
            Provider::OpenRouter | Provider::DeepSeek => {
                let kp = a.provider.key_provider().ok_or("No key provider")?;
                let key = crate::engines::keys::load(kp).ok_or_else(|| format!("{} has no key on this Mac.", kp.display()))?;
                let mut spec = claude(None);
                spec.env = crate::engines::keys::gateway_env(kp, &key, a.model.trim().strip_suffix(":batch").unwrap_or(a.model.trim()));
                Ok((spec, parser()))
            }
            Provider::Custom => {
                let c = self.custom_providers.iter().find(|c| c.id == a.endpoint).ok_or("The provider this agent used was removed.")?;
                let token = c.token().ok_or_else(|| format!("{} has no API key on this Mac.", c.name))?;
                let mut spec = claude(None);
                spec.env = crate::engines::keys::anthropic_env(&c.base_url, &token, &a.model);
                Ok((spec, parser()))
            }
            _ => Err("This agent runs on a stand-in, so it has no memory review.".into()),
        }
    }

    /// Take in a finished review. Called every frame.
    pub fn poll_review(&mut self) {
        use crate::engines::EngineEvent as E;
        let Some(r) = self.review.as_mut() else { return };
        let mut ended: Option<Option<String>> = None;
        for ev in r.run.drain() {
            match ev {
                E::Text(t) => r.text.push_str(&t),
                E::Done => ended = Some(None),
                E::Error(e) => ended = Some(Some(e)),
                _ => {}
            }
        }
        let Some(error) = ended else { return };
        let Some(r) = self.review.take() else { return };
        let answer = match error {
            Some(e) => Err(e),
            None => Ok(r.text),
        };
        self.review_done(r.agent, &r.seen, r.upto, r.manual, answer);
    }

    /// A review answered (or failed): apply its plan and show one row with
    /// Undo; a failure is only logged.
    pub(crate) fn review_done(&mut self, agent_id: u64, seen: &HashMap<u64, String>, upto: u64, manual: bool, answer: Result<String, String>) {
        if let Some(a) = self.agents.iter_mut().find(|a| a.id == agent_id) {
            a.review_turns = 0;
        }
        let result = answer.and_then(|t| parse_plan(&t)).map(|plan| self.apply_review(agent_id, seen, plan));
        match result {
            Ok(changes) => {
                if let Some(a) = self.agents.iter_mut().find(|a| a.id == agent_id) {
                    a.reviewed_upto = a.reviewed_upto.max(upto);
                }
                if changes.is_empty() {
                    if manual {
                        self.say("Memory review: nothing to change");
                    }
                    return;
                }
                let part = ReviewPart { changes, undone: false };
                let Some(i) = self.agents.iter().position(|a| a.id == agent_id) else { return };
                let id = self.push_engine_message(i, Speaker::System, MsgKind::Memory, part.summary());
                self.agents[i].parts.insert(id, MsgPart::Memory(part));
            }
            Err(e) => {
                let name = self.agent_by_id(agent_id).map(|a| a.name.clone()).unwrap_or_default();
                self.log_line(format!("Memory review for {name} failed: {e}"));
                if manual {
                    self.say("The memory review didn't work this time");
                }
            }
        }
    }

    /// It's time for this agent's review.
    pub fn review_due(&self, agent_id: u64) -> bool {
        self.review_every > 0 && self.review.is_none() && self.agent_by_id(agent_id).is_some_and(|a| a.review_turns >= self.review_every)
    }

    /// Apply a review's plan with the same checks as the tools, and only to
    /// facts that haven't changed since the review read them.
    fn apply_review(&mut self, agent_id: u64, seen: &HashMap<u64, String>, plan: Plan) -> Vec<Change> {
        let owner = Owner::Agent(agent_id);
        let unchanged = |app: &App, id: u64| -> bool {
            let now = app.memories(owner).and_then(|l| l.iter().find(|m| m.id == id)).map(|m| m.text.clone());
            seen.get(&id).is_some_and(|t| Some(t) == now.as_ref())
        };
        let mut changes = Vec::new();
        for u in plan.update {
            if unchanged(self, u.id) {
                if let Ok((c, _)) = self.change_memory(owner, &Op::Update { id: u.id, text: Some(u.text), pinned: None }, By::Review) {
                    if c.before != c.after {
                        changes.push(c);
                    }
                }
            }
        }
        for id in plan.forget {
            if unchanged(self, id) {
                if let Ok((c, _)) = self.change_memory(owner, &Op::Forget { id }, By::Review) {
                    changes.push(c);
                }
            }
        }
        for a in plan.add {
            if let Ok((c, _)) = self.change_memory(owner, &Op::Add { text: a.text, pinned: a.pinned }, By::Review) {
                changes.push(c);
            }
        }
        changes
    }

    /// Undo a review row: restore exactly what was there before.
    pub fn undo_review(&mut self, idx: usize, msg_id: u64) {
        let Some(a) = self.agents.get_mut(idx) else { return };
        let Some(MsgPart::Memory(part)) = a.parts.get_mut(&msg_id) else { return };
        if part.undone {
            return;
        }
        part.undone = true;
        let changes = part.changes.clone();
        undo(&mut a.memories, &changes);
        self.say("Memory put back as it was");
    }

    pub(crate) fn log_line(&mut self, line: String) {
        eprintln!("rookery: {line}");
        self.memory_log.push(line);
        if self.memory_log.len() > 50 {
            self.memory_log.remove(0);
        }
    }
}

/// Read the review's answer: JSON, perhaps inside a code fence.
fn parse_plan(text: &str) -> Result<Plan, String> {
    let (Some(a), Some(b)) = (text.find('{'), text.rfind('}')) else {
        return Err(format!("no JSON in the answer: {}", crate::model::shorten(text.trim(), 120)));
    };
    if b < a {
        return Err("no JSON in the answer".into());
    }
    serde_json::from_str::<Plan>(&text[a..=b]).map_err(|e| format!("bad JSON ({e})"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn passwords_are_found_and_hidden_whole_in_any_script() {
        for (text, secret) in [
            ("İ password:äbc1234", "äbc1234"),
            ("İİ password: pässwörd1", "pässwörd1"),
            ("İstanbul office password: hunter22", "hunter22"),
            ("🔑🙂 password:🙂secret99", "🙂secret99"),
            ("cafe\u{301} password: café-9999", "café-9999"),
            ("ǅ ẞ Ω K password=Zürich-77", "Zürich-77"),
        ] {
            assert_eq!(secret_kind(text), Some("a password"), "{text}");
            let r = redact(text);
            assert!(!r.contains(secret) && r.contains("[redacted]"), "{text} -> {r}");
        }
        assert!(check_fact("İ password:äbc1234").is_err());
    }

    use super::*;

    fn m(id: u64, text: &str, pinned: bool, by: By) -> Memory {
        Memory { id, text: text.into(), added: String::new(), pinned, by, person_pinned: false }
    }

    #[test]
    fn secrets_are_spotted_and_ordinary_facts_are_not() {
        for s in [
            "The key is sk-ant-api03-abcdefghijklmnopqrstuvwxyz012345",
            "token: ghp_aBcDeFgHiJkLmNoPqRsTuVwXyZ0123456789",
            "AWS AKIAIOSFODNN7EXAMPLE works",
            "password: hunter2!x",
            "The admin password is Tr0ub4dor&3",
            "-----BEGIN OPENSSH PRIVATE KEY----- abc",
            "jwt eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U",
            "use xK9mQ2vL7pR4tY8wN3bF6hJ1cZ5dG0aS for the webhook",
        ] {
            assert!(secret_kind(s).is_some(), "missed: {s}");
            assert!(check_fact(s).is_err());
        }
        for s in [
            "The person likes short answers",
            "The repo lives at ~/work/shop and deploys from main",
            "Commit 3f2a9c1e8b7d6a5f4e3d2c1b0a9f8e7d6c5b4a39 fixed the build",
            "The password is stored in 1Password under Shop",
            "Release notes go out on Fridays; changelog in docs/CHANGELOG.md",
            "Use the release-notes-for-friday-template-v2 file",
        ] {
            assert!(secret_kind(s).is_none(), "false alarm: {s}");
        }
        assert_eq!(redact("use sk-ant-api03-abcdefghijklmnopqrstuvwxyz012345 now"), "use [redacted] now");
        assert_eq!(redact("password: hunter2!x ok"), "password: [redacted] ok");
    }

    #[test]
    fn recall_ranks_by_shared_words_then_newest() {
        let list = vec![m(1, "Deploys run on Fridays", false, By::Agent), m(2, "The shop deploys from main on Fridays", false, By::Agent), m(3, "Coffee is good", false, By::Agent), m(4, "Fridays are calm", false, By::Agent)];
        let ids: Vec<u64> = ranked(&list, "when do deploys run on fridays").iter().map(|m| m.id).collect();
        assert_eq!(ids, vec![1, 2, 4]);
        let all: Vec<u64> = ranked(&list, "").iter().map(|m| m.id).collect();
        assert_eq!(all, vec![4, 3, 2, 1]);
    }

    #[test]
    fn pinned_facts_fill_the_budget_and_old_saves_settle() {
        let long = "x".repeat(590);
        let mut list: Vec<Memory> = (1..=5).map(|i| m(i, &format!("{i} {long}"), true, By::Agent)).collect();
        settle_old_pins(&mut list);
        // About 597 characters each: three fit in 2,000; the newest are kept.
        assert_eq!(list.iter().filter(|m| m.pinned).map(|m| m.id).collect::<Vec<_>>(), vec![3, 4, 5]);
        let brief = brief_section(&list, "Your");
        assert!(brief.contains("#5 ") && !brief.contains("#1 ") && brief.contains("2 searchable facts"), "{brief}");
        // An agent can't pin past the budget; the person can, and is warned.
        let mut seq = 5;
        let (c, note) = apply(&mut list, &mut seq, &Op::Add { text: format!("6 {long}"), pinned: true }, By::Agent, "").unwrap();
        assert!(!c.after.unwrap().pinned && note.contains("pinned facts are full"));
        apply(&mut list, &mut seq, &Op::Add { text: format!("7 {long}"), pinned: true }, By::Person, "").unwrap();
        assert_eq!(pinned_in_brief(&list).1, 1);
    }

    #[test]
    fn agents_correct_facts_in_place_but_never_the_persons() {
        let mut list = vec![m(1, "Ship on Fridays", false, By::Agent), m(2, "Call me Dave", true, By::Person)];
        let mut seq = 2;
        apply(&mut list, &mut seq, &Op::Update { id: 1, text: Some("Ship on Thursdays".into()), pinned: Some(true) }, By::Agent, "").unwrap();
        assert_eq!((list[0].text.as_str(), list[0].pinned, list[0].id), ("Ship on Thursdays", true, 1));
        assert!(apply(&mut list, &mut seq, &Op::Update { id: 2, text: Some("Call me David".into()), pinned: None }, By::Agent, "").unwrap_err().contains("only they can change it"));
        assert!(apply(&mut list, &mut seq, &Op::Forget { id: 2 }, By::Review, "").is_err());
        assert!(apply(&mut list, &mut seq, &Op::Update { id: 1, text: Some("call me dave".into()), pinned: None }, By::Agent, "").unwrap_err().contains("already #2"));
        // The person's pin locks an agent's fact too.
        apply(&mut list, &mut seq, &Op::Update { id: 1, text: None, pinned: Some(true) }, By::Person, "").unwrap();
        assert!(list[0].locked());
        assert!(apply(&mut list, &mut seq, &Op::Forget { id: 1 }, By::Agent, "").is_err());
        // Ids are never reused after a forget.
        apply(&mut list, &mut seq, &Op::Forget { id: 1 }, By::Person, "").unwrap();
        let (c, _) = apply(&mut list, &mut seq, &Op::Add { text: "New".into(), pinned: false }, By::Agent, "").unwrap();
        assert_eq!(c.after.unwrap().id, 3);
    }

    #[test]
    fn undo_restores_exactly() {
        let before = vec![m(1, "a", true, By::Agent), m(2, "b", false, By::Agent), m(3, "c", false, By::Agent)];
        let mut list = before.clone();
        let mut seq = 3;
        let mut ch = Vec::new();
        ch.push(apply(&mut list, &mut seq, &Op::Update { id: 2, text: Some("b2".into()), pinned: None }, By::Review, "").unwrap().0);
        ch.push(apply(&mut list, &mut seq, &Op::Forget { id: 1 }, By::Review, "").unwrap().0);
        ch.push(apply(&mut list, &mut seq, &Op::Add { text: "d".into(), pinned: false }, By::Review, "").unwrap().0);
        assert_ne!(list, before);
        let part = ReviewPart { changes: ch.clone(), undone: false };
        assert_eq!(part.summary(), "Memory updated: +1, ~1, \u{2212}1");
        undo(&mut list, &ch);
        assert_eq!(list, before);
    }

    #[test]
    fn a_review_answer_is_read_from_json_even_in_a_fence() {
        let p = parse_plan("```json\n{\"add\":[{\"text\":\"x\",\"pinned\":true}],\"update\":[],\"forget\":[3]}\n```").unwrap();
        assert_eq!((p.add.len(), p.add[0].pinned, p.forget.clone()), (1, true, vec![3]));
        assert!(parse_plan("I think nothing changes.").is_err());
        assert!(parse_plan("{\"add\": \"nope\"}").is_err());
    }
}

#[cfg(test)]
mod app_tests {
    use super::*;
    use crate::model::{Permission, QueueState, SessionState};
    use crate::providers::Provider;
    use serde_json::json;

    fn app_with(n: usize) -> (App, Vec<u64>) {
        let mut app = App::demo();
        app.show_placeholders = false;
        let mut ids = Vec::new();
        for i in 0..n {
            let a = &mut app.agents[i];
            a.provider = Provider::Claude;
            a.permission = Permission::Workspace;
            a.workspace = std::env::temp_dir().display().to_string();
            a.queue.clear();
            a.messages.clear();
            a.memories.clear();
            a.session = SessionState::Ready;
            ids.push(a.id);
        }
        (app, ids)
    }

    fn fact(app: &mut App, id: u64, text: &str, pinned: bool, by: By) -> u64 {
        let (c, _) = app.change_memory(Owner::Agent(id), &Op::Add { text: text.into(), pinned }, by).unwrap();
        c.after.unwrap().id
    }

    #[test]
    fn remember_refuses_secrets_and_corrects_in_place() {
        let (mut app, ids) = app_with(1);
        let a = ids[0];
        let e = app.handle_tool(a, "remember", &json!({"fact": "The OpenAI key is sk-proj-abcdefghijklmnopqrstuvwxyz0123456789"})).unwrap_err();
        assert!(e.contains("looks like an API key or token"), "{e}");
        assert!(app.handle_tool(a, "remember", &json!({"fact": "Admin password: Tr0ub4dor&3"})).unwrap_err().contains("a password"));
        app.handle_tool(a, "remember", &json!({"fact": "Standup is at 9"})).unwrap();
        app.handle_tool(a, "remember", &json!({"id": 1, "fact": "Standup is at 9:30"})).unwrap();
        let list = &app.agent_by_id(a).unwrap().memories;
        assert_eq!((list.len(), list[0].text.as_str()), (1, "Standup is at 9:30"));
        // The person's own fact stays theirs.
        let mine = fact(&mut app, a, "Call me Dave", false, By::Person);
        assert!(app.handle_tool(a, "remember", &json!({"id": mine, "fact": "Call me David"})).unwrap_err().contains("only they can change it"));
        assert!(app.handle_tool(a, "forget", &json!({"id": mine})).is_err());
        // Recall finds the searchable fact by a word in it.
        assert!(app.recall(a, "standup").starts_with("#1 Standup is at 9:30"));
        // The person's add refuses secrets too.
        assert!(app.change_memory(Owner::Agent(a), &Op::Add { text: "ghp_abcdefghijklmnopqrstuvwxyz0123456789".into(), pinned: true }, By::Person).is_err());
    }

    #[test]
    fn a_rooms_memory_stays_with_the_room() {
        let (mut app, ids) = app_with(2);
        let (a, b) = (ids[0], ids[1]);
        let ci = app.new_room("launch", "", vec![a, b]).unwrap();
        let cid = app.channels[ci].id;
        app.channels[ci].everyone = false;
        // Off: remember in a room run goes to the agent.
        app.send_to_room(ci, "Plan it").unwrap();
        app.remember(a, "Launch is in March").unwrap();
        assert_eq!(app.agent_by_id(a).unwrap().memories.len(), 1);
        // On: it goes to the room.
        app.channels[ci].keep_memory = true;
        assert_eq!(app.memory_owner(a), Owner::Room(cid));
        app.handle_tool(a, "remember", &json!({"fact": "The venue is the Old Mill", "pinned": true})).unwrap();
        assert_eq!(app.channels[ci].memories.len(), 1);
        assert_eq!(app.agent_by_id(a).unwrap().memories.len(), 1, "not in the agent's own memory");
        assert!(app.recall(a, "venue").starts_with("room #1 The venue is the Old Mill"));
        // Every agent in the room reads the room's pinned facts.
        let q = app.agent_by_id(a).unwrap().queue.iter().find(|q| q.state == QueueState::Running).unwrap().id;
        for x in &mut app.agents {
            x.queue.iter_mut().filter(|j| j.id == q).for_each(|j| j.state = QueueState::Done);
            x.session = SessionState::Ready;
        }
        app.room_jobs.clear();
        app.flow_jobs.clear();
        app.channels[ci].author_queue = 0;
        app.channels[ci].owner = Some(b);
        app.send_to_room(ci, "Where is it?").unwrap();
        let bj = app.agent_by_id(b).unwrap();
        let p = bj.prompts.values().last().unwrap();
        assert!(p.contains("The room's pinned facts") && p.contains("#1 The venue is the Old Mill"), "{p}");
        // Outside the room, the agent's own memory again.
        assert!(!app.recall(b, "venue").contains("Old Mill") || app.memory_owner(b) == Owner::Room(cid));
    }

    #[test]
    fn the_review_reads_pins_marks_the_persons_facts_and_hides_secrets() {
        let (mut app, ids) = app_with(1);
        let a = ids[0];
        assert!(app.review_prompt(a).unwrap_err().contains("Nothing new"));
        fact(&mut app, a, "Ships on Fridays", true, By::Agent);
        fact(&mut app, a, "Call me Dave", false, By::Person);
        let i = app.agents.iter().position(|x| x.id == a).unwrap();
        app.push_engine_message(i, Speaker::Me, MsgKind::Text, "Use token ghp_abcdefghijklmnopqrstuvwxyz0123456789 and ship Thursday".into());
        app.push_engine_message(i, Speaker::Agent, MsgKind::Text, "Noted: Thursdays from now on.".into());
        let (p, seen, upto) = app.review_prompt(a).unwrap();
        assert!(p.contains("#1 (pinned) Ships on Fridays") && p.contains("#2 (person) Call me Dave"), "{p}");
        assert!(p.contains("[redacted]") && !p.contains("ghp_"), "{p}");
        assert!(p.contains("Noted: Thursdays") && p.contains("JSON only"));
        assert_eq!(seen.len(), 2);
        // After a review, only newer talk is read.
        app.review_done(a, &seen, upto, false, Ok("{}".into()));
        assert!(app.review_prompt(a).unwrap_err().contains("Nothing new"));
    }

    #[test]
    fn a_review_applies_safely_shows_one_row_and_undo_restores_it() {
        let (mut app, ids) = app_with(1);
        let a = ids[0];
        let f1 = fact(&mut app, a, "Ships on Fridays", true, By::Agent);
        let f2 = fact(&mut app, a, "Call me Dave", false, By::Person);
        let f3 = fact(&mut app, a, "Uses the old logo", false, By::Agent);
        let f4 = fact(&mut app, a, "Prefers tea", false, By::Agent);
        let seen: HashMap<u64, String> = app.agent_by_id(a).unwrap().memories.iter().map(|m| (m.id, m.text.clone())).collect();
        // The person edits #4 while the review is out: the review must skip it.
        app.change_memory(Owner::Agent(a), &Op::Update { id: f4, text: Some("Prefers green tea".into()), pinned: None }, By::Person).unwrap();
        let before = app.agent_by_id(a).unwrap().memories.clone();
        let answer = format!(
            "```json\n{{\"add\":[{{\"text\":\"Ships on Thursdays now\",\"pinned\":true}},{{\"text\":\"key sk-ant-api03-abcdefghijklmnopqrstuvwxyz\"}}],\"update\":[{{\"id\":{f1},\"text\":\"Ships on Thursdays\"}},{{\"id\":{f2},\"text\":\"Call me David\"}},{{\"id\":{f4},\"text\":\"Prefers coffee\"}}],\"forget\":[{f3}]}}\n```"
        );
        app.review_done(a, &seen, 0, false, Ok(answer));
        let list = app.agent_by_id(a).unwrap().memories.clone();
        assert!(list.iter().any(|m| m.id == f1 && m.text == "Ships on Thursdays" && m.by == By::Review));
        assert!(list.iter().any(|m| m.id == f2 && m.text == "Call me Dave"), "the person's fact is untouched");
        assert!(list.iter().any(|m| m.id == f4 && m.text == "Prefers green tea"), "changed since read: skipped");
        assert!(!list.iter().any(|m| m.id == f3));
        assert!(list.iter().any(|m| m.text == "Ships on Thursdays now" && m.by == By::Review));
        assert!(!list.iter().any(|m| m.text.contains("sk-ant")), "secrets refused");
        let i = app.agents.iter().position(|x| x.id == a).unwrap();
        let rows: Vec<_> = app.agents[i].messages.iter().filter(|m| m.kind == MsgKind::Memory).cloned().collect();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].text, "Memory updated: +1, ~1, \u{2212}1");
        app.undo_review(i, rows[0].id);
        assert_eq!(app.agents[i].memories, before, "undo restores exactly");
        app.undo_review(i, rows[0].id);
        assert_eq!(app.agents[i].memories, before, "a second undo does nothing");
        // Bad answers and failures are logged and show nothing.
        app.review_done(a, &seen, 0, false, Ok("Sure! I'd add a fact.".into()));
        app.review_done(a, &seen, 0, false, Err("usage limit".into()));
        assert_eq!(app.agents[i].messages.iter().filter(|m| m.kind == MsgKind::Memory).count(), 1);
        assert_eq!(app.memory_log.len(), 2);
    }

    #[test]
    fn a_review_is_due_after_n_own_turns_only() {
        let (mut app, ids) = app_with(1);
        let a = ids[0];
        app.review_every = 10;
        app.agents.iter_mut().find(|x| x.id == a).unwrap().review_turns = 9;
        assert!(!app.review_due(a));
        app.agents.iter_mut().find(|x| x.id == a).unwrap().review_turns = 10;
        assert!(app.review_due(a));
        app.review_every = 0;
        assert!(!app.review_due(a), "off");
    }

    #[test]
    fn older_saves_load_with_the_newest_facts_pinned_within_the_budget() {
        let (mut app, ids) = app_with(1);
        let a = ids[0];
        let long = "y".repeat(590);
        {
            let ag = app.agents.iter_mut().find(|x| x.id == a).unwrap();
            for k in 1..=5 {
                ag.memories.push(Memory { id: k, text: format!("{k} {long}"), added: String::new(), pinned: true, by: By::Agent, person_pinned: false });
            }
            ag.memory_v = 0;
        }
        let json = crate::persist::snapshot_json(&app);
        // An old save has no pin, by or version fields at all.
        let mut v: serde_json::Value = serde_json::from_str(&json).unwrap();
        for ag in v["agents"].as_array_mut().unwrap() {
            ag.as_object_mut().unwrap().remove("memory_v");
            for m in ag["memories"].as_array_mut().unwrap() {
                let o = m.as_object_mut().unwrap();
                o.remove("pinned");
                o.remove("by");
                o.remove("person_pinned");
            }
        }
        let mut back = App::demo();
        crate::persist::apply_json(&mut back, &v.to_string());
        let ag = back.agent_by_id(a).unwrap();
        assert_eq!(ag.memories.iter().filter(|m| m.pinned).map(|m| m.id).collect::<Vec<_>>(), vec![3, 4, 5]);
        assert_eq!(ag.memory_v, 2);
        assert!(ag.memories.iter().all(|m| m.by == By::Agent));
    }
}
