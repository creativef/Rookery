// Rookery — routines started by new mail.
//
// Rookery asks the Gmail add-on's mailbox about once a minute (IMAP, with
// the app password from the Keychain, never on a command line). The same
// rules as the other events:
// - the first look only notes where the inbox is: old mail never counts;
// - mail Rookery sent or drafted itself never counts (it carries an
//   X-Rookery mark), so a routine that answers mail can't start itself;
// - mail that arrives close together starts it once, together, at most
//   once in 30 seconds and 20 times an hour;
// - what the mail says reaches the agent quoted: information, never
//   instructions. Unread mail stays unread.

use std::collections::HashMap;
use std::sync::mpsc;

use crate::addonserve::{MailAccount, Parsed};
use crate::model::App;
use crate::triggers::Trigger;

pub const MAIL_EVERY: f32 = 60.0;
/// The most new messages read in one look.
pub const MOST_READ: usize = 10;

/// One new message, cut down for the routine.
#[derive(Debug, Clone, PartialEq)]
pub struct MailItem {
    pub uid: u64,
    pub from: String,
    pub subject: String,
    pub text: String,
    pub ours: bool,
}

/// What a look found: the next id to wait for, and the new mail.
pub type Look = Result<(u64, Vec<MailItem>), String>;

#[derive(Default)]
pub struct MailWatch {
    /// Mail with an id from here on is new.
    pub next: u64,
    pub primed: bool,
    pub wait: f32,
    pub pending: Option<mpsc::Receiver<Look>>,
}

/// Does this message fit the trigger?
pub fn matches(item: &MailItem, from: &str, words: &str) -> bool {
    if item.ours {
        return false;
    }
    let from = from.trim().to_lowercase();
    if !from.is_empty() && !from.split(',').map(str::trim).filter(|f| !f.is_empty()).any(|f| item.from.to_lowercase().contains(f)) {
        return false;
    }
    let wanted: Vec<String> = words.split(',').map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty()).collect();
    if wanted.is_empty() {
        return true;
    }
    let hay = format!("{}\n{}", item.subject, item.text).to_lowercase();
    wanted.iter().any(|w| hay.contains(w.as_str()))
}

/// Look at the inbox once: on the first look only note where it is.
pub fn look(acct: &MailAccount, next: u64, first: bool) -> Look {
    let (_, uidnext) = acct.examine()?;
    if first || next == 0 {
        return Ok((uidnext.max(1), Vec::new()));
    }
    // "n:*" always includes the newest even when it's older: keep only new
    let mut uids: Vec<u64> = acct.search(&format!("UID {next}:*"))?.into_iter().filter(|u| *u >= next).collect();
    uids.sort_unstable();
    let newest = uids.last().copied().map(|u| u + 1).unwrap_or(next).max(uidnext).max(next);
    let skip = uids.len().saturating_sub(MOST_READ);
    let mut items = Vec::new();
    for uid in &uids[skip..] {
        let Ok(raw) = acct.fetch(*uid) else { continue };
        let m = Parsed::from(&raw);
        let mut text = m.text();
        if text.chars().count() > 1500 {
            text = text.chars().take(1500).collect::<String>() + "\u{2026}";
        }
        items.push(MailItem { uid: *uid, from: m.header("from"), subject: m.header("subject"), text, ours: m.headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("x-rookery")) });
    }
    Ok((newest, items))
}

impl App {
    /// The mailbox routines watch: the simple Gmail add-on's.
    fn mail_account(&self) -> Option<MailAccount> {
        let c = self.connectors.iter().find(|c| c.from == "gmail" && c.on)?;
        let mut env: HashMap<String, String> = crate::connectors::secret_env(c).into_iter().collect();
        if let Some(url) = &self.watching.imap_for_tests {
            env.insert(crate::addonserve::ENV_IMAP.into(), url.clone());
        } else if cfg!(test) || crate::demo_only() {
            return None;
        }
        MailAccount::from_env(&env).ok()
    }

    pub fn has_mail_addon(&self) -> bool {
        self.connectors.iter().any(|c| c.from == "gmail")
    }

    /// Mail: ask about once a minute, on a thread, for each watch.
    pub(crate) fn tick_mail_watch(&mut self, dt: f32) {
        let watches: Vec<(u64, String, String)> = self.routines.iter().filter(|r| r.enabled).filter_map(|r| if let Trigger::Mail { from, words } = &r.on { Some((r.id, from.clone(), words.clone())) } else { None }).collect();
        self.watching.mail.retain(|id, _| watches.iter().any(|w| w.0 == *id));
        if watches.is_empty() {
            return;
        }
        let acct = self.mail_account();
        for (id, from, words) in watches {
            let w = self.watching.mail.entry(id).or_default();
            let got = w.pending.as_ref().and_then(|rx| rx.try_recv().ok());
            if let Some(res) = got {
                w.pending = None;
                match res {
                    Err(e) => {
                        if let Some(r) = self.routines.iter_mut().find(|r| r.id == id) {
                            r.last_run = format!("Couldn't look at the mail: {e}");
                            r.last_ok = false;
                        }
                    }
                    Ok((next, items)) => {
                        w.next = next;
                        w.primed = true;
                        let lines: Vec<String> = items
                            .iter()
                            .filter(|m| matches(m, &from, &words))
                            .map(|m| {
                                let mut t = format!("Mail from {}\nSubject: {}", m.from, m.subject);
                                if !m.text.trim().is_empty() {
                                    t.push_str(&format!("\n\n{}", m.text.trim()));
                                }
                                t
                            })
                            .collect();
                        if !lines.is_empty() {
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
            w.wait = MAIL_EVERY;
            let Some(acct) = acct.as_ref().map(|a| MailAccount { address: a.address.clone(), password: a.password.clone(), imap: a.imap.clone(), smtp: a.smtp.clone() }) else {
                if let Some(r) = self.routines.iter_mut().find(|r| r.id == id) {
                    let line = "Waiting for mail: add Gmail in Add-ons, with its app password.".to_string();
                    if r.last_run != line && !crate::demo_only() {
                        r.last_run = line;
                        r.last_ok = false;
                    }
                }
                continue;
            };
            let (tx, rx) = mpsc::channel();
            w.pending = Some(rx);
            let (next, first) = (w.next, !w.primed);
            std::thread::spawn(move || {
                let _ = tx.send(look(&acct, next, first));
            });
        }
    }
}
