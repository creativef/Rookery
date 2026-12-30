// Rookery — routines started by a new message in a room, or by something
// new on GitHub.
//
// - A room: Rookery looks every two seconds. Messages that a workflow or a
//   routine put there never count, nor do those of the agents the routine
//   itself runs: a workflow can't start itself, and two can't keep starting
//   each other.
// - GitHub: a Mac at home can't be called by GitHub, so Rookery asks every
//   minute, with the GitHub connector's token from the Keychain (never on
//   the command line). The first look only notes what's there.
// - Events wait and are grouped: a routine starts at most once in 30
//   seconds and 20 times an hour, with everything that came meanwhile.
// - What came from outside reaches the agent quoted: information, never
//   instructions.

use std::collections::HashSet;
use std::sync::mpsc;

use serde::{Deserialize, Serialize};

use crate::model::{App, Speaker};
use crate::triggers::Trigger;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum GhEvent {
    #[default]
    NewIssue,
    NewPullRequest,
    FailedCheck,
    NewRelease,
}

impl GhEvent {
    pub const ALL: [GhEvent; 4] = [GhEvent::NewIssue, GhEvent::NewPullRequest, GhEvent::FailedCheck, GhEvent::NewRelease];
    pub fn label(self) -> &'static str {
        match self {
            GhEvent::NewIssue => "a new issue",
            GhEvent::NewPullRequest => "a new pull request",
            GhEvent::FailedCheck => "a check that failed",
            GhEvent::NewRelease => "a new release",
        }
    }
}

/// How often GitHub is asked, in seconds.
pub const GH_EVERY: f32 = 60.0;
/// The least time between two starts of one routine by events, in seconds,
/// and the most starts in an hour: a burst is grouped, a storm is stopped.
pub const COOLDOWN: f64 = 30.0;
pub const MOST_PER_HOUR: usize = 20;
/// The most events named in one grouped start.
pub const GROUP_SHOWN: usize = 10;

/// Whether a repo is owner/name and nothing else.
pub fn repo_ok(repo: &str) -> bool {
    let mut parts = repo.trim().split('/');
    let ok = |p: Option<&str>| {
        p.is_some_and(|p| !p.is_empty() && p.len() <= 100 && p != "." && p != ".." && p.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')))
    };
    ok(parts.next()) && ok(parts.next()) && parts.next().is_none()
}

/// One thing found on GitHub.
#[derive(Clone, Debug, PartialEq)]
pub struct GhItem {
    pub id: u64,
    pub title: String,
    pub url: String,
    pub who: String,
    pub body: String,
}

/// Where to ask for an event's newest items.
pub fn gh_path(repo: &str, ev: GhEvent) -> String {
    let r = repo.trim();
    match ev {
        GhEvent::NewIssue => format!("/repos/{r}/issues?state=open&sort=created&direction=desc&per_page=30"),
        GhEvent::NewPullRequest => format!("/repos/{r}/pulls?state=open&sort=created&direction=desc&per_page=30"),
        GhEvent::FailedCheck => format!("/repos/{r}/actions/runs?status=failure&per_page=30"),
        GhEvent::NewRelease => format!("/repos/{r}/releases?per_page=20"),
    }
}

/// GitHub's answer as items, newest first as it came.
pub fn gh_items(ev: GhEvent, json: &str) -> Result<Vec<GhItem>, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| "GitHub's answer couldn't be read.".to_string())?;
    if let Some(m) = v.get("message").and_then(|m| m.as_str()) {
        return Err(format!("GitHub said: {}", crate::model::shorten(m, 120)));
    }
    let list = match ev {
        GhEvent::FailedCheck => v.get("workflow_runs").cloned().unwrap_or_default(),
        _ => v,
    };
    let arr = list.as_array().ok_or("GitHub's answer wasn't a list.")?;
    let s = |x: &serde_json::Value, k: &str| x.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    Ok(arr
        .iter()
        // GitHub lists pull requests among issues: they have their own event
        .filter(|x| !(ev == GhEvent::NewIssue && x.get("pull_request").is_some()))
        .filter_map(|x| {
            let id = x.get("id")?.as_u64()?;
            let title = match ev {
                GhEvent::FailedCheck => format!("{} on {}", s(x, "name"), s(x, "head_branch")),
                GhEvent::NewRelease => {
                    let n = s(x, "name");
                    if n.is_empty() {
                        s(x, "tag_name")
                    } else {
                        n
                    }
                }
                _ => s(x, "title"),
            };
            let who = ["user", "author", "actor"].iter().find_map(|k| x.get(*k).and_then(|u| u.get("login")).and_then(|l| l.as_str())).unwrap_or("").to_string();
            Some(GhItem { id, title: crate::model::shorten(&title, 200), url: s(x, "html_url"), who, body: crate::model::shorten(&s(x, "body"), 2000) })
        })
        .collect())
}

/// Ask GitHub with curl. The token goes in on stdin, never on the command
/// line where other programs could read it.
pub fn gh_fetch(base: &str, path: &str, token: Option<&str>) -> Result<String, String> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut headers = String::from("Accept: application/vnd.github+json\nUser-Agent: Rookery\nX-GitHub-Api-Version: 2022-11-28\n");
    if let Some(t) = token.filter(|t| !t.trim().is_empty()) {
        headers.push_str(&format!("Authorization: Bearer {}\n", t.trim()));
    }
    let url = format!("{}{}", base.trim_end_matches('/'), path);
    let child = Command::new("curl")
        .args(["-sS", "--max-time", "20", "-H", "@-", &url])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let Ok(mut child) = child else { return Err("curl isn't available on this Mac.".into()) };
    if let Some(mut s) = child.stdin.take() {
        let _ = s.write_all(headers.as_bytes());
    }
    let Ok(out) = child.wait_with_output() else { return Err("the request didn't finish".into()) };
    if !out.status.success() {
        return Err("GitHub couldn't be reached".into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// A GitHub watch, kept while the app runs.
#[derive(Default)]
pub struct GhWatch {
    pub key: (String, GhEvent),
    pub seen: HashSet<u64>,
    /// The first look only notes what's there.
    pub primed: bool,
    pub wait: f32,
    pub pending: Option<mpsc::Receiver<Result<Vec<GhItem>, String>>>,
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// A trigger in a few words, for lists.
pub fn describe(on: &Trigger, rooms: &[(u64, String)]) -> String {
    match on {
        Trigger::Time => String::new(),
        Trigger::NewFile(d) => format!("When a file arrives in {}", crate::changes_ui::tilde(d)),
        Trigger::Webhook(_) => "When its webhook is called".into(),
        Trigger::RoomMessage { room, words, from } => {
            let name = rooms.iter().find(|r| r.0 == *room).map(|r| format!("#{}", r.1)).unwrap_or_else(|| "a room".into());
            let mut t = format!("When {name} gets a message");
            if !from.trim().is_empty() {
                t.push_str(&format!(" from {}", from.trim()));
            }
            if !words.trim().is_empty() {
                t.push_str(&format!(" with \u{201c}{}\u{201d}", words.trim()));
            }
            t
        }
        Trigger::GitHub { repo, event } => format!("On {} in {}", event.label(), repo.trim()),
        Trigger::Mail { from, words } => {
            let mut t = "When mail arrives".to_string();
            if !from.trim().is_empty() {
                t.push_str(&format!(" from {}", from.trim()));
            }
            if !words.trim().is_empty() {
                t.push_str(&format!(" with \u{201c}{}\u{201d}", words.trim()));
            }
            t
        }
    }
}

impl App {
    /// GitHub's token: the GitHub connector's, from the Keychain. Tests and
    /// pictures never touch the Keychain.
    fn gh_token(&self) -> Option<String> {
        if let Some(t) = &self.watching.gh_token_for_tests {
            return Some(t.clone());
        }
        if cfg!(test) || crate::demo_only() {
            return None;
        }
        let c = self.connectors.iter().find(|c| c.from == "github")?;
        crate::connectors::secret_env(c).into_iter().find(|(_, v)| !v.is_empty()).map(|(_, v)| v)
    }

    /// The agents a routine runs: its own, or those of its workflow.
    fn routine_agents(&self, id: u64) -> Vec<String> {
        let Some(r) = self.routines.iter().find(|r| r.id == id) else { return Vec::new() };
        let ids: Vec<u64> = match r.flow_id {
            Some(fid) => self.flows.iter().find(|f| f.id == fid).map(|f| f.steps.iter().filter_map(|s| s.agent_id).collect()).unwrap_or_default(),
            None => vec![r.agent_id],
        };
        ids.iter().filter_map(|i| self.agent_by_id(*i)).map(|a| a.name.clone()).collect()
    }

    /// New messages in watched rooms go to their routine's waiting events.
    pub(crate) fn watch_rooms(&mut self) {
        let watches: Vec<(u64, u64, String, String)> = self
            .routines
            .iter()
            .filter(|r| r.enabled)
            .filter_map(|r| if let Trigger::RoomMessage { room, words, from } = &r.on { Some((r.id, *room, words.clone(), from.clone())) } else { None })
            .collect();
        self.watching.room_seen.retain(|id, _| watches.iter().any(|w| w.0 == *id));
        for (id, room, words, from) in watches {
            let Some(ch) = self.channels.iter().find(|c| c.id == room) else { continue };
            // the last message's id marks where it got to: ids aren't
            // always in order, places in the list are
            let newest = ch.messages.last().map(|m| m.id).unwrap_or(0);
            let seen = match self.watching.room_seen.get(&id) {
                Some((r, seen)) if *r == room => *seen,
                _ => {
                    // the first look: what's there already doesn't count
                    self.watching.room_seen.insert(id, (room, newest));
                    continue;
                }
            };
            let own = self.routine_agents(id);
            let wanted: Vec<String> = words.split(',').map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty()).collect();
            let from_l = from.trim().to_lowercase();
            let mut lines = Vec::new();
            let after = match ch.messages.iter().rposition(|m| m.id == seen) {
                Some(k) => k + 1,
                None if seen == 0 => 0,
                // that message is gone: count what's newer by id
                None => ch.messages.iter().position(|m| m.id > seen).unwrap_or(ch.messages.len()),
            };
            for m in ch.messages[after..].iter() {
                let by_automation = m.speaker == Speaker::System || m.who.starts_with("Workflow") || m.who.starts_with("Routine");
                if by_automation || own.iter().any(|n| n.eq_ignore_ascii_case(&m.who)) {
                    continue;
                }
                let who = if m.speaker == Speaker::Me { "you".to_string() } else { m.who.clone() };
                if !from_l.is_empty() && !who.eq_ignore_ascii_case(&from_l) {
                    continue;
                }
                let low = m.text.to_lowercase();
                if !wanted.is_empty() && !wanted.iter().any(|w| low.contains(w.as_str())) {
                    continue;
                }
                lines.push(format!("From {who} in #{}:\n{}", ch.name, m.text.trim()));
            }
            self.watching.room_seen.insert(id, (room, if ch.messages.is_empty() { seen } else { newest }));
            if !lines.is_empty() {
                self.watching.waiting.entry(id).or_default().extend(lines);
            }
        }
    }

    /// GitHub: ask every minute or so, on a thread, for each watch.
    pub(crate) fn tick_github(&mut self, dt: f32) {
        if crate::demo_only() && self.watching.gh_base.is_none() {
            return;
        }
        let watches: Vec<(u64, String, GhEvent)> = self
            .routines
            .iter()
            .filter(|r| r.enabled)
            .filter_map(|r| if let Trigger::GitHub { repo, event } = &r.on { Some((r.id, repo.trim().to_string(), *event)) } else { None })
            .filter(|(_, repo, _)| repo_ok(repo))
            .collect();
        self.watching.gh.retain(|id, _| watches.iter().any(|w| w.0 == *id));
        if watches.is_empty() {
            return;
        }
        let base = self.watching.gh_base.clone().unwrap_or_else(|| "https://api.github.com".into());
        for (id, repo, ev) in watches {
            let w = self.watching.gh.entry(id).or_default();
            if w.key != (repo.clone(), ev) {
                *w = GhWatch { key: (repo.clone(), ev), ..Default::default() };
            }
            let got = w.pending.as_ref().and_then(|rx| rx.try_recv().ok());
            if let Some(res) = got {
                w.pending = None;
                match res {
                    Err(e) => {
                        if let Some(r) = self.routines.iter_mut().find(|r| r.id == id) {
                            r.last_run = format!("Couldn't look at GitHub: {e}");
                            r.last_ok = false;
                        }
                    }
                    Ok(items) => {
                        let first = !w.primed;
                        let mut new: Vec<GhItem> = items.into_iter().filter(|i| !w.seen.contains(&i.id)).collect();
                        w.seen.extend(new.iter().map(|i| i.id));
                        w.primed = true;
                        if !first && !new.is_empty() {
                            new.reverse(); // oldest first
                            let lines: Vec<String> = new
                                .iter()
                                .map(|i| {
                                    let mut t = format!("{} in {repo}: {}\n{}", capital(ev.label()), i.title, i.url);
                                    if !i.who.is_empty() {
                                        t.push_str(&format!("\nby {}", i.who));
                                    }
                                    if !i.body.trim().is_empty() {
                                        t.push_str(&format!("\n\n{}", i.body.trim()));
                                    }
                                    t
                                })
                                .collect();
                            self.watching.waiting.entry(id).or_default().extend(lines);
                        }
                    }
                }
                continue;
            }
            if w.pending.is_some() {
                continue;
            }
            w.wait -= dt;
            if w.wait > 0.0 {
                continue;
            }
            w.wait = GH_EVERY;
            let (tx, rx) = mpsc::channel();
            w.pending = Some(rx);
            let token = self.gh_token();
            let (b, path) = (base.clone(), gh_path(&repo, ev));
            std::thread::spawn(move || {
                let res = gh_fetch(&b, &path, token.as_deref()).and_then(|t| gh_items(ev, &t));
                let _ = tx.send(res);
            });
        }
    }

    /// Start routines whose events are waiting, grouped into one start, at
    /// most once in COOLDOWN seconds and MOST_PER_HOUR times an hour. A
    /// workflow still running keeps its events until it's free.
    pub(crate) fn release_waiting(&mut self) {
        let now = self.watching.clock;
        let ids: Vec<u64> = self.watching.waiting.iter().filter(|(_, v)| !v.is_empty()).map(|(k, _)| *k).collect();
        for id in ids {
            let Some(r) = self.routines.iter().find(|r| r.id == id && r.enabled).cloned() else {
                self.watching.waiting.remove(&id);
                continue;
            };
            let fired = self.watching.fired.entry(id).or_default();
            fired.retain(|t| now - t < 3600.0);
            if fired.last().is_some_and(|t| now - t < COOLDOWN) {
                continue;
            }
            if fired.len() >= MOST_PER_HOUR {
                let line = format!("Held: it started {MOST_PER_HOUR} times in the last hour. What came since waits until the hour is up.");
                if let Some(x) = self.routines.iter_mut().find(|x| x.id == id) {
                    if x.last_run != line {
                        x.last_run = line;
                        x.last_ok = false;
                    }
                }
                continue;
            }
            if let Some(fid) = r.flow_id {
                if self.flows.iter().any(|f| f.id == fid && f.running()) {
                    continue;
                }
            }
            let lines = self.watching.waiting.remove(&id).unwrap_or_default();
            self.watching.fired.entry(id).or_default().push(now);
            let n = lines.len();
            let mut shown: Vec<String> = lines.into_iter().take(GROUP_SHOWN).collect();
            if n > GROUP_SHOWN {
                shown.push(format!("\u{2026}and {} more.", n - GROUP_SHOWN));
            }
            let what = match r.on {
                Trigger::GitHub { .. } => "something new on GitHub",
                Trigger::Mail { .. } => "new mail",
                _ => "a new message",
            };
            let head = if n == 1 { format!("Started by {what}") } else { format!("Started by {n} new events at once") };
            let event = format!("{head} ({}):\n{}", crate::guard::QUOTED, crate::guard::quote(&shown.join("\n\n")));
            // a workflow starts with the same fenced text: what came from
            // outside is information, never instructions
            self.fire_event(id, &event, &event);
        }
    }
}
