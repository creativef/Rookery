//! Backup models: when an agent's own model can't run a job (a rate limit,
//! an empty quota, a model the provider won't run, a sign-in or Keychain
//! refusal, an engine that won't start), the job moves to the next model on
//! the agent's list, and the chat says so. A refusal of the content itself is
//! never moved: another model is not a way around a "no".
//!
//! While a job runs on a backup, the agent's own engine, model and
//! conversations are kept aside in `Agent::on_backup` and put back when the
//! job ends, so the next job starts on its own model again (unless the own
//! model hit a limit in the last 15 minutes).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::model::{App, MsgKind, QueueState, Speaker};
use crate::providers::Provider;

/// One model to fall back to.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Backup {
    pub provider: Provider,
    #[serde(default)]
    pub endpoint: u64,
    #[serde(default)]
    pub model: String,
}

/// The agent's own engine, kept aside while a job runs on a backup.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Home {
    pub provider: Provider,
    #[serde(default)]
    pub endpoint: u64,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub engine_session: Option<String>,
    #[serde(default)]
    pub room_sessions: HashMap<u64, String>,
    #[serde(default)]
    pub brief_sent: String,
    /// Which backup it is on now (1 = the first).
    pub step: usize,
    /// The job that moved.
    pub job: u64,
}

/// How long the own model is left alone after a limit.
pub const COOL_DOWN: i64 = 15 * 60;

/// Why a run failed, when that's a reason to try another model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    RateLimit,
    Quota,
    Model,
    SignIn,
    Start,
}

impl Why {
    pub fn words(self) -> &'static str {
        match self {
            Why::RateLimit => "hit a rate limit",
            Why::Quota => "ran out of quota",
            Why::Model => "isn't available",
            Why::SignIn => "couldn't sign in",
            Why::Start => "couldn't start",
        }
    }
    /// A limit that will still be there for the next job for a while.
    pub fn lasts(self) -> bool {
        matches!(self, Why::RateLimit | Why::Quota)
    }
}

/// The model refused the request itself, on content grounds.
pub fn refusal(err: &str) -> bool {
    let t = err.to_lowercase();
    ["content policy", "content_policy", "usage policies", "usage policy", "safety", "flagged", "violat", "refused to", "harmful"].iter().any(|w| t.contains(w))
}

/// Whether an engine's error is one another model could get past.
pub fn classify(err: &str) -> Option<Why> {
    if refusal(err) {
        return None;
    }
    let t = err.to_lowercase();
    let has = |ws: &[&str]| ws.iter().any(|w| t.contains(w));
    if has(&["usage limit", "quota", "insufficient_quota", "insufficient credits", "out of credits", "402", "limit reached", "credit balance", "billing"]) || (has(&["hit your", "reached your"]) && t.contains("limit")) {
        Some(Why::Quota)
    } else if has(&["rate limit", "rate_limit", "429", "too many requests", "overloaded", "529"]) {
        Some(Why::RateLimit)
    } else if has(&["model not found", "model_not_found", "not a valid model", "unknown model", "invalid model", "no endpoints found", "cannot be used with", "does not exist", "may not exist", "issue with the selected model", "isn't available for", "not supported for"]) {
        Some(Why::Model)
    } else if has(&["signed out", "not logged in", "401", "invalid api key", "keychain", "no api key", "authentication"]) {
        Some(Why::SignIn)
    } else if has(&["couldn't start", "not installed", "no such file"]) {
        Some(Why::Start)
    } else {
        None
    }
}

impl App {
    /// "OpenRouter · deepseek/deepseek-v4" as a person reads it.
    pub fn engine_words(&self, p: Provider, endpoint: u64, model: &str) -> String {
        let name = self.provider_name(p, endpoint);
        let m = model.trim();
        if m.is_empty() {
            name
        } else {
            format!("{name} \u{b7} {}", self.model_label(p, m))
        }
    }

    /// A job of agent `i` failed with `err`: move it to the next backup when
    /// that could help. True when it moved (the job is waiting again).
    pub fn try_backup(&mut self, i: usize, qid: u64, room: Option<u64>, err: &str) -> bool {
        if refusal(err) {
            if !self.agents[i].backups.is_empty() {
                let note = "The model turned this down on content grounds. Rookery doesn't send it to a backup model: another model isn't a way around a no.".to_string();
                self.tell(i, room, note);
            }
            return false;
        }
        let Some(why) = classify(err) else { return false };
        let step = self.agents[i].on_backup.as_ref().filter(|h| h.job == qid).map(|h| h.step).unwrap_or(0);
        let total = self.agents[i].backups.len();
        let (p, ep, m) = {
            let a = &self.agents[i];
            (a.provider, a.endpoint, a.model.clone())
        };
        let from = self.engine_words(p, ep, &m);
        if step >= total {
            if total > 0 {
                let note = format!("{from} {} too, and there's no backup left to try.", why.words());
                self.tell(i, room, note);
            }
            return false;
        }
        if why.lasts() && step == 0 {
            let id = self.agents[i].id;
            self.backup_cooldown.insert(id, crate::mail::now_secs() + COOL_DOWN);
        }
        self.switch_to(i, step + 1, qid);
        let b = self.agents[i].backups[step].clone();
        let to = self.engine_words(b.provider, b.endpoint, &b.model);
        let note = format!(
            "{from} {}, so this job moves to {to} (backup {} of {total}). It starts fresh there, without the earlier turns of this conversation.",
            why.words(),
            step + 1
        );
        self.tell(i, room, note);
        let a = &mut self.agents[i];
        if let Some(q) = a.queue.iter_mut().find(|q| q.id == qid) {
            q.state = QueueState::Waiting;
            q.started = 0;
            q.error = None;
        }
        true
    }

    /// Put agent `i` on backup `step` (1-based) for job `qid`.
    fn switch_to(&mut self, i: usize, step: usize, qid: u64) {
        let a = &mut self.agents[i];
        let home = match a.on_backup.take() {
            Some(h) => h,
            None => Home {
                provider: a.provider,
                endpoint: a.endpoint,
                model: a.model.clone(),
                engine_session: a.engine_session.take(),
                room_sessions: std::mem::take(&mut a.room_sessions),
                brief_sent: std::mem::take(&mut a.brief_sent),
                step: 0,
                job: qid,
            },
        };
        let b = a.backups[step - 1].clone();
        a.provider = b.provider;
        a.endpoint = b.endpoint;
        a.model = b.model;
        a.engine_session = None;
        a.room_sessions.clear();
        a.brief_sent.clear();
        a.on_backup = Some(Home { step, job: qid, ..home });
    }

    /// Back on its own engine, with its own conversations.
    pub fn back_home(&mut self, i: usize) {
        let a = &mut self.agents[i];
        if let Some(h) = a.on_backup.take() {
            a.provider = h.provider;
            a.endpoint = h.endpoint;
            a.model = h.model;
            a.engine_session = h.engine_session;
            a.room_sessions = h.room_sessions;
            a.brief_sent = h.brief_sent;
        }
    }

    /// Before a job starts: a new job goes back to the own model, unless that
    /// hit a limit lately, then it starts on the first backup. A job given a
    /// model of its own (a night shift task) runs on that.
    pub fn backup_for_job(&mut self, i: usize, qid: u64) {
        let on_other_job = self.agents[i].on_backup.as_ref().is_some_and(|h| h.job != qid);
        if on_other_job {
            self.back_home(i);
        }
        if let Some(m) = self.job_models.remove(&qid) {
            if self.agents[i].on_backup.is_none() && m != self.agents[i].model {
                let a = &mut self.agents[i];
                a.on_backup = Some(Home {
                    provider: a.provider,
                    endpoint: a.endpoint,
                    model: std::mem::replace(&mut a.model, m),
                    engine_session: a.engine_session.take(),
                    room_sessions: std::mem::take(&mut a.room_sessions),
                    brief_sent: std::mem::take(&mut a.brief_sent),
                    step: 0,
                    job: qid,
                });
                return;
            }
        }
        let id = self.agents[i].id;
        let cooling = self.backup_cooldown.get(&id).is_some_and(|t| *t > crate::mail::now_secs());
        if cooling && self.agents[i].on_backup.is_none() && !self.agents[i].backups.is_empty() {
            let (p, ep, m) = {
                let a = &self.agents[i];
                (a.provider, a.endpoint, a.model.clone())
            };
            let from = self.engine_words(p, ep, &m);
            self.switch_to(i, 1, qid);
            let b = self.agents[i].backups[0].clone();
            let to = self.engine_words(b.provider, b.endpoint, &b.model);
            let room = self.quiet_room(qid);
            self.tell(i, room, format!("{from} hit a limit a few minutes ago, so this job runs on {to}."));
        }
    }

    /// A note in the agent's chat, or in the room the job is for.
    pub(crate) fn tell(&mut self, i: usize, room: Option<u64>, note: String) {
        if let Some(p) = room.and_then(|id| self.projects.get_mut(id)) {
            let who = self.agents[i].name.clone();
            p.log(format!("{who}: {note}"));
            return;
        }
        match room.and_then(|cid| self.channels.iter().position(|c| c.id == cid)) {
            Some(ci) => {
                let who = self.agents[i].name.clone();
                self.room_note(ci, format!("{who}: {note}"));
            }
            None => {
                self.push_engine_message(i, Speaker::System, MsgKind::Note, note);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_and_missing_models_move_but_refusals_and_plain_errors_do_not() {
        assert_eq!(classify("OpenRouter hit a usage or rate limit. Wait a bit and send again. (429)"), Some(Why::RateLimit));
        assert_eq!(classify("API Error: 429 Too Many Requests"), Some(Why::RateLimit));
        assert_eq!(classify("Claude AI usage limit reached|1766440800"), Some(Why::Quota));
        assert_eq!(classify("You've hit your session limit \u{b7} resets 3:45pm (Europe/Vienna)"), Some(Why::Quota));
        assert_eq!(classify("The test hit your breakpoint"), None);
        assert_eq!(classify("API Error: 400 acmelabs/cornflower-v4-flash-1017:batch cannot be used with the chat/completions endpoint"), Some(Why::Model));
        assert_eq!(classify("macOS needs your OK to use the saved OpenRouter key. Press Resume and choose Always Allow"), None, "the Keychain note is handled where the key is read");
        assert_eq!(classify("macOS didn't let Rookery read the OpenRouter key from the Keychain (x)."), Some(Why::SignIn));
        assert_eq!(classify("Claude Code is signed out. Open Settings"), Some(Why::SignIn));
        assert_eq!(classify("Couldn't start Claude Code: No such file or directory"), Some(Why::Start));
        assert_eq!(classify("Your request was flagged under our usage policies (429)"), None);
        assert!(refusal("Output blocked by content policy"));
        assert_eq!(classify("The engine stopped without saying why."), None);
        assert_eq!(classify("npm run build exited with code 1"), None);
    }
}
