// Rookery — a workflow's versions, and one workflow as a file to share.
//
// Versions: every change that stays put for a moment keeps a version (the
// last 50), with what changed in plain words. Moving a step around doesn't
// count as a change. A run records the version it used. Restoring an old
// version is itself a change, so it keeps a version too.
//
// Sharing: one workflow as a small file. It carries the steps, the links,
// and what the steps need (the agents' names, roles and instructions, the
// rooms' names, the routines that start it), never runs, chats, keys,
// webhook addresses or folders on this Mac. On import the person matches
// each agent and room, or makes a new agent; routines come in switched off.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use serde::{Deserialize, Serialize};

use crate::flow::{Flow, Link, OutputTo, Step, StepKind};
use crate::model::{App, Permission};
use crate::templates::TAgent;
use crate::triggers::Trigger;

pub const MAX_VERSIONS: usize = 50;
pub const FORMAT: u32 = 1;
/// The biggest workflow file read.
pub const MAX_FILE: usize = 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FlowVersion {
    pub n: u32,
    pub when: String,
    /// What changed, in plain words.
    pub what: String,
    pub name: String,
    pub steps: Vec<Step>,
    pub links: Vec<Link>,
}

/// A step's settings, leaving out where it sits on the canvas.
fn settings_json(s: &Step) -> String {
    let mut c = s.clone();
    c.x = 0.0;
    c.y = 0.0;
    serde_json::to_string(&c).unwrap_or_default()
}

/// Whether two steps do the same thing (their place on the canvas aside).
pub fn same_settings(a: &Step, b: &Step) -> bool {
    settings_json(a) == settings_json(b)
}

fn fingerprint(name: &str, steps: &[Step], links: &[Link]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    name.trim().hash(&mut h);
    for s in steps {
        settings_json(s).hash(&mut h);
    }
    serde_json::to_string(links).unwrap_or_default().hash(&mut h);
    h.finish()
}

pub fn flow_fingerprint(f: &Flow) -> u64 {
    fingerprint(&f.name, &f.steps, &f.links)
}

fn version_fingerprint(v: &FlowVersion) -> u64 {
    fingerprint(&v.name, &v.steps, &v.links)
}

fn quoted(s: &str) -> String {
    format!("\u{201c}{}\u{201d}", s.trim())
}

/// What changed from one version to the next, in a line.
pub fn describe(before: &FlowVersion, f: &Flow) -> String {
    let mut out: Vec<String> = Vec::new();
    if before.name.trim() != f.name.trim() {
        out.push(format!("Renamed the workflow to {}", quoted(&f.name)));
    }
    let name_of = |steps: &[Step], id: u64| steps.iter().find(|s| s.id == id).map(|s| s.name.clone()).unwrap_or_default();
    for s in f.steps.iter().filter(|s| !before.steps.iter().any(|b| b.id == s.id)) {
        out.push(format!("Added {}", quoted(&s.name)));
    }
    for b in before.steps.iter().filter(|b| !f.steps.iter().any(|s| s.id == b.id)) {
        out.push(format!("Removed {}", quoted(&b.name)));
    }
    for s in &f.steps {
        let Some(b) = before.steps.iter().find(|b| b.id == s.id) else { continue };
        if same_settings(b, s) {
            continue;
        }
        if b.name.trim() != s.name.trim() {
            out.push(format!("Renamed {} to {}", quoted(&b.name), quoted(&s.name)));
            let mut renamed = b.clone();
            renamed.name = s.name.clone();
            if same_settings(&renamed, s) {
                continue;
            }
        }
        let what = if b.text != s.text {
            match s.kind {
                StepKind::Approval => "the question of",
                StepKind::Note => "the note",
                _ => "the task of",
            }
        } else if b.agent_id != s.agent_id {
            "who does"
        } else if b.op != s.op || b.value != s.value || b.mode != s.mode {
            "the condition of"
        } else if b.rounds != s.rounds {
            "the rounds of"
        } else if b.checklist != s.checklist {
            "the checklist of"
        } else if b.output != s.output || b.folder != s.folder || b.channel_id != s.channel_id {
            "where the answer goes from"
        } else {
            "the settings of"
        };
        out.push(format!("Changed {what} {}", quoted(&s.name)));
    }
    for l in f.links.iter().filter(|l| !before.links.contains(l)) {
        out.push(format!("Connected {} to {}", name_of(&f.steps, l.from), name_of(&f.steps, l.to)));
    }
    for l in before.links.iter().filter(|l| !f.links.contains(l)) {
        out.push(format!("Took away the link from {} to {}", name_of(&before.steps, l.from), name_of(&before.steps, l.to)));
    }
    if out.is_empty() {
        return "Small changes".into();
    }
    let n = out.len();
    let mut line = out.into_iter().take(3).collect::<Vec<_>>().join("; ");
    if n > 3 {
        line.push_str(&format!("; and {} more", n - 3));
    }
    line
}

impl App {
    /// Keep a version of the workflow as it is now, unless the latest is
    /// the same. Returns the version's number.
    pub fn save_flow_version(&mut self, fi: usize) -> u32 {
        let when = self.now_label();
        let Some(f) = self.flows.get_mut(fi) else { return 0 };
        let fp = flow_fingerprint(f);
        if let Some(v) = f.versions.last() {
            if version_fingerprint(v) == fp {
                return v.n;
            }
        }
        let (n, what) = match f.versions.last() {
            Some(v) => (v.n + 1, describe(v, f)),
            None if f.runs.is_empty() => (1, "First version".to_string()),
            None => (1, "As it was before versions were kept".to_string()),
        };
        push_version(f, n, when, what);
        n
    }

    /// Every second or so: a workflow changed and left alone for two
    /// seconds keeps a version.
    pub fn tick_flow_versions(&mut self, dt: f32) {
        self.watching.version_acc += dt;
        if self.watching.version_acc < 1.0 {
            return;
        }
        self.watching.version_acc = 0.0;
        for fi in 0..self.flows.len() {
            let f = &self.flows[fi];
            let fp = flow_fingerprint(f);
            let saved = f.versions.last().map(version_fingerprint);
            if saved == Some(fp) {
                self.watching.version_seen.remove(&f.id);
                continue;
            }
            let id = f.id;
            let steady = match self.watching.version_seen.get_mut(&id) {
                Some((seen, n)) if *seen == fp => {
                    *n += 1;
                    *n >= 2
                }
                _ => {
                    self.watching.version_seen.insert(id, (fp, 0));
                    // a workflow with no versions yet keeps its first at once
                    saved.is_none()
                }
            };
            if steady {
                self.save_flow_version(fi);
                self.watching.version_seen.remove(&id);
            }
        }
    }

    /// Put an old version back. That's a change too: it keeps a version.
    pub fn restore_flow_version(&mut self, fi: usize, n: u32) -> Result<(), String> {
        let when = self.now_label();
        let Some(f) = self.flows.get_mut(fi) else { return Err("That workflow is gone.".into()) };
        if f.running() {
            return Err("It's running. Stop it before restoring an old version.".into());
        }
        let Some(v) = f.versions.iter().find(|v| v.n == n).cloned() else { return Err("That version is no longer kept.".into()) };
        // keep what's there now first, if it was never saved
        let fp = flow_fingerprint(f);
        if f.versions.last().map(version_fingerprint) != Some(fp) {
            let next = f.versions.last().map_or(1, |l| l.n + 1);
            let what = f.versions.last().map(|l| describe(l, f)).unwrap_or_else(|| "First version".into());
            push_version(f, next, when.clone(), what);
        }
        f.name = v.name.clone();
        f.steps = v.steps.clone();
        f.links = v.links.clone();
        let next = f.versions.last().map_or(1, |l| l.n + 1);
        push_version(f, next, when, format!("Restored version {n}"));
        self.flow_step_sel = 0;
        Ok(())
    }
}

fn push_version(f: &mut Flow, n: u32, when: String, what: String) {
    f.versions.push(FlowVersion { n, when, what, name: f.name.clone(), steps: f.steps.clone(), links: f.links.clone() });
    if f.versions.len() > MAX_VERSIONS {
        let extra = f.versions.len() - MAX_VERSIONS;
        f.versions.drain(0..extra);
    }
}

// ------------------------------------------------------------------ sharing

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SharedRoom {
    pub id: u64,
    pub name: String,
}

/// A routine that starts the workflow, without its address or folder.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SharedTrigger {
    pub name: String,
    pub on: Trigger,
    #[serde(default)]
    pub when: crate::routines::When,
    #[serde(default)]
    pub task: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct SharedAgent {
    /// The id the file's steps use.
    pub id: u64,
    #[serde(flatten)]
    pub agent: TAgent,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct SharedFlow {
    pub rookery_workflow: u32,
    pub name: String,
    pub steps: Vec<Step>,
    pub links: Vec<Link>,
    #[serde(default)]
    pub agents: Vec<SharedAgent>,
    #[serde(default)]
    pub rooms: Vec<SharedRoom>,
    #[serde(default)]
    pub triggers: Vec<SharedTrigger>,
}

/// Text that may leave this Mac: home folders become ~, and anything that
/// looks like a key is taken out.
pub fn clean(text: &str) -> String {
    let mut t = crate::guard::scrub(text).0;
    if let Some(home) = std::env::var_os("HOME") {
        let home = home.to_string_lossy().to_string();
        if home.len() > 1 {
            t = t.replace(&home, "~");
        }
    }
    // anyone's home folder, not only this one's
    let mut out = String::new();
    let mut rest = t.as_str();
    while let Some(i) = rest.find("/Users/") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 7..];
        let end = after.find(|c: char| c == '/' || c.is_whitespace()).unwrap_or(after.len());
        out.push('~');
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

fn clean_trigger(on: &Trigger) -> Trigger {
    match on {
        Trigger::Webhook(_) => Trigger::Webhook(String::new()),
        Trigger::NewFile(_) => Trigger::NewFile(String::new()),
        other => other.clone(),
    }
}

impl App {
    /// One workflow as a file's text.
    pub fn export_flow(&self, fi: usize) -> Result<String, String> {
        let f = self.flows.get(fi).ok_or("That workflow is gone.")?;
        let mut steps = f.steps.clone();
        for s in &mut steps {
            s.text = clean(&s.text);
            s.value = clean(&s.value);
            s.checklist = clean(&s.checklist);
            s.name = clean(&s.name);
            s.folder.clear();
        }
        let used: Vec<u64> = {
            let mut v: Vec<u64> = steps.iter().filter_map(|s| s.agent_id).collect();
            v.sort();
            v.dedup();
            v
        };
        let agents = used
            .iter()
            .filter_map(|id| self.agent_by_id(*id))
            .map(|a| SharedAgent {
                id: a.id,
                agent: TAgent {
                    name: a.name.clone(),
                    handle: a.handle.clone(),
                    role: clean(&a.role),
                    instructions: clean(&a.instructions),
                    provider: a.provider,
                    model: a.model.clone(),
                    reasoning: a.reasoning,
                    palette: a.palette,
                    seed: a.seed,
                    browser_on: a.browser_on,
                },
            })
            .collect();
        let mut room_ids: Vec<u64> = steps.iter().filter_map(|s| s.channel_id).collect();
        let triggers: Vec<SharedTrigger> = self
            .routines
            .iter()
            .filter(|r| r.flow_id == Some(f.id))
            .map(|r| {
                if let Trigger::RoomMessage { room, .. } = &r.on {
                    room_ids.push(*room);
                }
                SharedTrigger { name: clean(&r.name), on: clean_trigger(&r.on), when: r.when.clone(), task: clean(&r.task) }
            })
            .collect();
        room_ids.sort();
        room_ids.dedup();
        let rooms = room_ids.iter().filter_map(|id| self.channels.iter().find(|c| c.id == *id)).map(|c| SharedRoom { id: c.id, name: c.name.clone() }).collect();
        let shared = SharedFlow { rookery_workflow: FORMAT, name: clean(&f.name), steps, links: f.links.clone(), agents, rooms, triggers };
        serde_json::to_string_pretty(&shared).map_err(|e| e.to_string())
    }
}

/// How an agent the file needs is found here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentPick {
    Use(u64),
    Create,
}

/// A file read and waiting for the person's yes.
#[derive(Clone)]
pub struct ImportPlan {
    pub file: SharedFlow,
    pub agents: Vec<AgentPick>,
    pub rooms: Vec<Option<u64>>,
    /// The safety check of everything in the file.
    pub check: crate::skillscan::Report,
}

/// Read a workflow file. Refuses what isn't one, or is broken.
pub fn read_shared(text: &str) -> Result<SharedFlow, String> {
    if text.len() > MAX_FILE {
        return Err("That file is too big to be a workflow.".into());
    }
    let probe: serde_json::Value = serde_json::from_str(text).map_err(|_| "That isn't a workflow file.".to_string())?;
    match probe.get("rookery_workflow").and_then(|v| v.as_u64()) {
        None => return Err("That isn't a Rookery workflow file.".into()),
        Some(v) if v as u32 > FORMAT => return Err("That workflow is from a newer Rookery. Update Rookery first.".into()),
        _ => {}
    }
    let (f, _) = crate::lenient::read::<SharedFlow>(text).map_err(|_| "That workflow file is damaged.".to_string())?;
    if f.steps.is_empty() || f.steps.len() > 200 || f.links.len() > 400 {
        return Err("A workflow file holds 1 to 200 steps.".into());
    }
    if f.steps.iter().filter(|s| s.kind == StepKind::Start).count() != 1 {
        return Err("That workflow file has no single Start step.".into());
    }
    let mut ids: Vec<u64> = f.steps.iter().map(|s| s.id).collect();
    ids.sort();
    ids.dedup();
    if ids.len() != f.steps.len() || f.links.iter().any(|l| !ids.contains(&l.from) || !ids.contains(&l.to)) {
        return Err("That workflow file's links don't match its steps.".into());
    }
    Ok(f)
}

impl App {
    /// The first guess at each agent and room: the same name here.
    pub fn plan_import(&self, file: SharedFlow) -> ImportPlan {
        let agents = file
            .agents
            .iter()
            .map(|a| match self.agents.iter().find(|x| !x.archived && x.provider.is_real() && x.name.eq_ignore_ascii_case(a.agent.name.trim())) {
                Some(x) => AgentPick::Use(x.id),
                None => AgentPick::Create,
            })
            .collect();
        let rooms = file.rooms.iter().map(|r| self.channels.iter().find(|c| !c.archived && c.name.eq_ignore_ascii_case(r.name.trim())).map(|c| c.id)).collect();
        let check = crate::skillscan::scan_json(&serde_json::to_value(&file).unwrap_or_default());
        ImportPlan { file, agents, rooms, check }
    }

    /// Add the workflow as planned. Returns its place in the list.
    pub fn apply_import(&mut self, plan: &ImportPlan) -> Result<usize, String> {
        if plan.check.verdict == crate::skillscan::Verdict::DontAdd {
            return Err("Rookery's safety check says don't add this file. See what it found.".into());
        }
        let file = &plan.file;
        // agents: the person's choice for each
        let keep_draft = self.draft.clone();
        let (keep_sel, keep_tab) = (self.selected, self.tab);
        let mut agent_map: HashMap<u64, u64> = HashMap::new();
        let mut made = 0;
        for (k, a) in file.agents.iter().enumerate() {
            match plan.agents.get(k).copied().unwrap_or(AgentPick::Create) {
                AgentPick::Use(id) if self.agent_by_id(id).is_some() => {
                    agent_map.insert(a.id, id);
                }
                _ => {
                    let t = &a.agent;
                    let mut name: String = t.name.trim().chars().take(40).collect();
                    if name.is_empty() {
                        name = "Newcomer".into();
                    }
                    let base = name.clone();
                    let mut n = 2;
                    while self.agents.iter().any(|x| x.name.eq_ignore_ascii_case(&name)) {
                        name = format!("{base} {n}");
                        n += 1;
                    }
                    let mut d = keep_draft.clone();
                    d.name = name.clone();
                    d.handle = format!("@{}", name.to_lowercase().replace(' ', "-"));
                    d.role = t.role.chars().take(120).collect();
                    d.instructions = crate::guard::scrub(&t.instructions).0.chars().take(20_000).collect();
                    d.provider = t.provider;
                    d.model = t.model.clone();
                    d.reasoning = t.reasoning;
                    // an agent from a file always starts by asking first
                    d.permission = Permission::Ask;
                    d.palette = t.palette;
                    d.avatar_seed = t.seed;
                    d.workspace = String::new();
                    d.browser_on = false;
                    d.editing = None;
                    self.draft = d;
                    self.add_agent_from_draft();
                    if let Some(x) = self.agents.last() {
                        agent_map.insert(a.id, x.id);
                    }
                    made += 1;
                }
            }
        }
        self.draft = keep_draft;
        self.selected = keep_sel.min(self.agents.len().saturating_sub(1));
        self.tab = keep_tab;
        let room_map: HashMap<u64, u64> = file.rooms.iter().zip(plan.rooms.iter()).filter_map(|(r, pick)| pick.map(|p| (r.id, p))).collect();
        let mut steps = file.steps.clone();
        for s in &mut steps {
            s.agent_id = s.agent_id.and_then(|id| agent_map.get(&id).copied());
            s.channel_id = s.channel_id.and_then(|id| room_map.get(&id).copied());
            s.folder.clear();
            if s.kind == StepKind::Output && s.output == OutputTo::File {
                // a folder on this Mac is the person's to pick
                s.output = OutputTo::File;
            }
        }
        let id = self.flows.iter().map(|f| f.id).max().unwrap_or(0) + 1;
        let mut name = file.name.trim().chars().take(60).collect::<String>();
        if name.is_empty() {
            name = "Imported workflow".into();
        }
        let base = name.clone();
        let mut n = 2;
        while self.flows.iter().any(|f| f.name.eq_ignore_ascii_case(&name)) {
            name = format!("{base} {n}");
            n += 1;
        }
        let when = self.now_label();
        let mut f = Flow { id, name, steps, links: file.links.clone(), runs: Vec::new(), versions: Vec::new() };
        push_version(&mut f, 1, when, "Imported from a file".into());
        self.flows.push(f);
        let fi = self.flows.len() - 1;
        // routines that start it come in switched off
        for t in &file.triggers {
            let rid = self.routines.iter().map(|r| r.id).max().unwrap_or(0) + 1;
            let agent = self.agents.iter().find(|a| a.provider.is_real() && !a.archived).map(|a| a.id).unwrap_or(0);
            let mut r = crate::model::Routine::blank(rid, agent);
            r.name = t.name.chars().take(80).collect();
            r.when = t.when.clone();
            r.timed = true;
            r.task = crate::guard::scrub(&t.task).0;
            r.flow_id = Some(id);
            r.enabled = false;
            r.on = match &t.on {
                Trigger::Webhook(_) => Trigger::Webhook(crate::bridge::new_token()),
                Trigger::RoomMessage { room, words, from } => Trigger::RoomMessage { room: room_map.get(room).copied().unwrap_or(0), words: words.clone(), from: from.clone() },
                other => other.clone(),
            };
            self.routines.push(r);
        }
        self.flow_sel = fi;
        self.flow_step_sel = 0;
        let made_note = if made > 0 { format!(", with {made} new agent{} that ask first", if made == 1 { "" } else { "s" }) } else { String::new() };
        self.say(format!("Imported \u{201c}{}\u{201d}{made_note}", self.flows[fi].name));
        Ok(fi)
    }
}
