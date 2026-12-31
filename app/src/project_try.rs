//! Trying what the agents need before the person approves the plan: the
//! engine answers, the folder can be written, programs are there, the agent's
//! own browser opens, and a page is reached, signed in or not.
//!
//! Every result is what Rookery saw, never an agent's word. Nothing the plan
//! names is run: programs are looked up, and only a fixed list is started,
//! with the option that prints its version. Pages are opened by Rookery in the
//! agent's own browser, by their plain address, and only public ones.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::engines::browser;
use crate::flow::JobOut;
use crate::model::{App, Permission, QueueState, SessionState};
use crate::projects::*;

/// The most one engine's short answer may cost.
pub const TRY_USD: f64 = 0.5;
/// How long an engine has to answer.
const ANSWER: i64 = 180;
/// How long the window stays open for a sign-in.
const SIGN_IN: Duration = Duration::from_secs(15 * 60);
/// Pages tried per project.
const PAGES: usize = 8;

// ------------------------------------------------------------ what's needed

/// What the plan says somebody needs for some lines.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Want {
    pub agent: u64,
    /// It's for testing those lines, not for building them.
    pub test: bool,
    pub items: Vec<u32>,
    pub programs: Vec<String>,
    pub browser: bool,
    /// Address, and whether it has to be signed in there.
    pub pages: Vec<(String, bool)>,
    pub commands: Vec<String>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum Need {
    Engine,
    Folder,
    Program(String),
    Browser,
    Page { url: String, signed_in: bool },
    /// Its engine, held to a no to commands.
    CommandsOff,
}

impl Need {
    /// Fits after "needs".
    pub fn words(&self) -> String {
        match self {
            Need::Engine => "its engine".into(),
            Need::Folder => "the project's folder".into(),
            Need::Program(p) => format!("the program {p}"),
            Need::Browser => "its own browser".into(),
            Need::CommandsOff => "its commands switched off".into(),
            Need::Page { url, signed_in } => format!("{}{}", short(url), if *signed_in { ", signed in" } else { "" }),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Found {
    /// In line to be tried.
    #[default]
    Waiting,
    Trying,
    Worked,
    /// Only the person can get it past this (a sign-in).
    Person,
    Failed,
    /// It wasn't tried, and `why` says why not.
    Untried,
}

impl Found {
    pub fn words(self) -> &'static str {
        match self {
            Found::Waiting | Found::Trying => "Trying\u{2026}",
            Found::Worked => "Worked",
            Found::Person => "Needs you",
            Found::Failed => "Didn't work",
            Found::Untried => "Not tried",
        }
    }
    pub fn open(self) -> bool {
        matches!(self, Found::Waiting | Found::Trying)
    }
}

/// One thing that was tried, and what Rookery saw.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Trial {
    pub id: u64,
    /// 0: for everyone.
    pub agent: u64,
    pub need: Need,
    /// The lines that need it.
    pub items: Vec<u32>,
    pub found: Found,
    pub why: String,
    #[serde(default)]
    pub at: i64,
    /// What trying it cost.
    #[serde(default)]
    pub usd: f64,
    #[serde(default)]
    pub tokens: u64,
    /// A sign-in that was missed while the work was going on.
    #[serde(default)]
    pub late: bool,
    /// The person pressed Open for a site the agent would ask about.
    #[serde(skip)]
    pub pressed: bool,
}

/// "example.com" or "example.com/shop"
fn short(url: &str) -> String {
    let u = url.split_once("://").map(|x| x.1).unwrap_or(url);
    crate::truncate(u.trim_start_matches("www.").trim_end_matches('/'), 60)
}

/// The address without what may do something or carry something: no name and
/// password, no question part. None when it isn't a web address.
pub fn plain_address(url: &str) -> Option<String> {
    let (scheme, rest) = url.trim().split_once("://")?;
    if !matches!(scheme.to_lowercase().as_str(), "http" | "https") {
        return None;
    }
    let rest = rest.split(['?', '#']).next()?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.rsplit('@').next()?;
    let u = format!("{}://{host}/{path}", scheme.to_lowercase());
    (browser::host_of(&u).is_some() && !u.contains(char::is_whitespace) && !crate::guard::url_leaks(&u)).then_some(u)
}

/// A site anyone can reach: not this Mac, and nothing on the network at home.
fn public(host: &str) -> bool {
    host.contains('.') && !host.contains(':') && !host.chars().all(|c| c.is_ascii_digit() || c == '.') && ![".local", ".localhost", ".internal", ".lan", ".home", ".test"].iter().any(|e| host.ends_with(e))
}

/// The needs an answer lists, with only what could be tried or shown.
pub fn wants_of(v: &Value, items: &[Item], called: impl Fn(&str) -> Option<u64>) -> Vec<Want> {
    let mut out = Vec::new();
    for x in v["needs"].as_array().into_iter().flatten().take(24) {
        let agent = called(x["agent"].as_str().unwrap_or("")).unwrap_or(0);
        let ns: Vec<u32> = numbers_of(x, "items").into_iter().filter(|n| items.iter().any(|i| i.n == *n)).collect();
        let first = ns.first().and_then(|n| items.iter().find(|i| i.n == *n));
        let mut pages: Vec<(String, bool)> = Vec::new();
        for p in x["pages"].as_array().into_iter().flatten().take(PAGES) {
            let url = p.as_str().or(p["url"].as_str()).and_then(plain_address);
            if let Some(u) = url.filter(|u| !pages.iter().any(|p| p.0 == *u)) {
                pages.push((u, p["signed_in"].as_bool().unwrap_or(false)));
            }
        }
        let clean = |k: &str, n: usize| texts_of(x, k, 8).into_iter().map(|t| crate::truncate(&crate::guard::scrub(&t).0, n)).collect::<Vec<_>>();
        let w = Want { agent, test: agent != 0 && first.is_some_and(|i| i.tester == agent && i.builder != agent), items: ns, programs: clean("programs", 40), browser: x["browser"].as_bool().unwrap_or(false) || !pages.is_empty(), pages, commands: clean("commands", 160) };
        if w.browser || !w.programs.is_empty() || !w.commands.is_empty() {
            out.push(w);
        }
    }
    out
}

impl Project {
    /// Who has this need now, with its lines: the team may have changed since
    /// the plan was written.
    fn doers(&self, w: &Want) -> Vec<(u64, Vec<u32>)> {
        let mut out: Vec<(u64, Vec<u32>)> = Vec::new();
        for i in w.items.iter().filter_map(|n| self.item(*n)).filter(|i| i.st != St::LeftOut) {
            let who = if i.builder == w.agent || i.tester == w.agent { w.agent } else if w.test { i.tester } else { i.builder };
            match out.iter_mut().find(|o| o.0 == who) {
                Some(o) => o.1.push(i.n),
                None => out.push((who, vec![i.n])),
            }
        }
        out.retain(|o| self.member(o.0).is_some());
        out
    }

    /// Who needs to run commands, for which lines, and which commands.
    pub fn commands_for(&self) -> Vec<(u64, Vec<u32>, Vec<String>)> {
        let mut out: Vec<(u64, Vec<u32>, Vec<String>)> = Vec::new();
        for w in self.wants.iter().filter(|w| !w.commands.is_empty()) {
            for (who, ns) in self.doers(w) {
                let k = out.iter().position(|o| o.0 == who).unwrap_or_else(|| {
                    out.push((who, Vec::new(), Vec::new()));
                    out.len() - 1
                });
                out[k].1.extend(ns);
                out[k].2.extend(w.commands.iter().cloned());
            }
        }
        for o in &mut out {
            o.1.sort_unstable();
            o.1.dedup();
            let mut seen = std::collections::HashSet::new();
            o.2.retain(|c| seen.insert(c.clone()));
        }
        out
    }
    /// The plan needs commands, and the person hasn't chosen yet.
    pub fn commands_open(&self) -> bool {
        self.commands_said.is_none() && !self.commands && !self.commands_for().is_empty()
    }
    /// This line needs commands, and the person said no.
    pub fn goes_without_commands(&self, n: u32) -> bool {
        self.commands_said == Some(false) && self.commands_for().iter().any(|c| c.1.contains(&n))
    }

    /// Everything worth trying for this plan and this team.
    fn to_try(&self) -> Vec<(u64, Need, Vec<u32>)> {
        let live = || self.items.iter().filter(|i| i.st != St::LeftOut);
        let mut out: Vec<(u64, Need, Vec<u32>)> = vec![(0, Need::Folder, live().map(|i| i.n).collect())];
        for m in &self.team {
            out.push((m.agent, Need::Engine, live().filter(|i| i.builder == m.agent || (i.tester == m.agent && !i.judge)).map(|i| i.n).collect()));
        }
        for w in &self.wants {
            let mut needs: Vec<Need> = w.programs.iter().map(|p| Need::Program(p.clone())).collect();
            if w.browser {
                needs.push(Need::Browser);
            }
            needs.extend(w.pages.iter().map(|(u, s)| Need::Page { url: u.clone(), signed_in: *s }));
            for (who, ns) in self.doers(w) {
                for need in &needs {
                    match out.iter_mut().find(|o| o.0 == who && o.1 == *need) {
                        Some(o) => {
                            o.2.extend(ns.iter().copied());
                            o.2.sort_unstable();
                            o.2.dedup();
                        }
                        None => out.push((who, need.clone(), ns.clone())),
                    }
                }
            }
        }
        out
    }

    /// Sign-ins the person missed while the work was going on.
    pub fn missed(&self) -> impl Iterator<Item = &Trial> {
        self.trials.iter().filter(|t| t.late && t.found != Found::Worked)
    }
    pub fn trying(&self) -> bool {
        self.trials.iter().any(|t| t.found.open())
    }
    /// What was found missing, or couldn't be tried.
    pub fn unmet(&self) -> impl Iterator<Item = &Trial> {
        self.trials.iter().filter(|t| matches!(t.found, Found::Failed | Found::Person | Found::Untried))
    }
    /// What this line needs and hasn't got.
    pub fn unmet_for(&self, n: u32) -> Option<&Trial> {
        self.unmet().find(|t| t.items.contains(&n))
    }
    pub fn tries_cost(&self) -> (f64, u64) {
        self.trials.iter().fold((0.0, 0), |(a, b), t| (a + t.usd, b + t.tokens))
    }
    /// What was tried for this agent (0: for everyone), for prompts.
    pub(crate) fn tried_part(&self, agent: u64) -> String {
        let v: Vec<String> = self.trials.iter().filter(|t| !t.found.open() && t.need != Need::Engine && (agent == 0 || t.agent == agent)).map(|t| format!("- {}: {}. {}", t.need.words(), t.found.words().to_lowercase(), t.why)).collect();
        if v.is_empty() { String::new() } else { format!("\nWhat Rookery itself tried before the start:\n{}\n", crate::guard::quote(&v.join("\n"))) }
    }
}

// ------------------------------------------------------------ what Rookery looks at

/// Write a new file, read it back and take it away again.
fn folder_try(dir: &Path) -> Result<(), String> {
    use std::io::Write;
    let say = |what: &str, e: std::io::Error| {
        let more = if e.kind() == std::io::ErrorKind::PermissionDenied { " macOS may be keeping Rookery out: look in System Settings, under Privacy & Security, Files and Folders." } else { "" };
        format!("Rookery couldn't {what} {}: {e}.{more}", crate::project_files::show(dir))
    };
    std::fs::read_dir(dir).map_err(|e| say("read", e))?;
    let f = dir.join(format!(".rookery-try-{}-{}", std::process::id(), crate::mail::now_secs()));
    std::fs::OpenOptions::new().write(true).create_new(true).open(&f).and_then(|mut o| o.write_all(b"ready")).map_err(|e| say("write in", e))?;
    let back = std::fs::read(&f);
    let gone = std::fs::remove_file(&f);
    match (back, gone) {
        (Ok(b), Ok(())) if b == b"ready" => Ok(()),
        (Err(e), _) => Err(say("read what it wrote in", e)),
        (_, Err(e)) => Err(say("take its own test file out of", e)),
        _ => Err(format!("What Rookery wrote in {} came back different.", crate::project_files::show(dir))),
    }
}

/// Programs Rookery starts itself, only to print their version.
const SAYS: [(&str, &str); 7] = [("node", "--version"), ("npm", "--version"), ("python3", "--version"), ("git", "--version"), ("ffmpeg", "-version"), ("cargo", "--version"), ("go", "version")];

/// Whether a program is on this Mac. A name from the plan is only looked up.
pub fn program_try(name: &str, path: &std::ffi::OsStr) -> (Found, String) {
    use std::os::unix::fs::PermissionsExt;
    if name.is_empty() || name.starts_with(['-', '.']) || !name.chars().all(|c| c.is_ascii_alphanumeric() || "._+-".contains(c)) {
        return (Found::Untried, "That isn't the name of a program, so Rookery didn't look for it.".into());
    }
    let runs = |p: &PathBuf| std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
    let Some(at) = std::env::split_paths(path).map(|d| d.join(name)).find(runs) else {
        return (Found::Failed, format!("There's no {name} on this Mac where agents can find it. Install it, then try again."));
    };
    let place = crate::project_files::show(&at);
    // Apple puts stand-ins there that only offer to install the real thing
    if at.starts_with("/usr/bin") && ["git", "python3", "pip3", "make", "clang", "gcc", "swift", "xcodebuild", "java", "javac"].contains(&name) {
        if name.starts_with("java") {
            return (Found::Untried, format!("macOS always has a {name} at {place}, and it may only offer to install the real one."));
        }
        let tools = crate::engines::auth::run_quick("/usr/bin/xcode-select", &["-p"], Duration::from_secs(5));
        if !tools.is_some_and(|(code, out, _)| code == Some(0) && Path::new(out.trim()).is_dir()) {
            return (Found::Failed, format!("{place} is only a placeholder until Apple's command line tools are installed."));
        }
    }
    let Some((_, how)) = SAYS.iter().find(|s| s.0 == name) else {
        return (Found::Worked, format!("It's at {place}. Rookery didn't start it."));
    };
    match crate::engines::auth::run_quick(&at.to_string_lossy(), &[how], Duration::from_secs(10)) {
        Some((Some(0), out, _)) => (Found::Worked, format!("It started and said \u{201c}{}\u{201d}.", crate::truncate(out.lines().next().unwrap_or("").trim(), 60))),
        Some((_, _, err)) => (Found::Failed, format!("It's at {place}, and it doesn't start: {}", crate::truncate(err.lines().next().unwrap_or("no reason given").trim(), 160))),
        None => (Found::Failed, format!("It's at {place}, and it doesn't start.")),
    }
}

/// What shows that nobody is signed in, or None.
pub fn signed_out(url: &str, page: &str) -> Option<String> {
    const WORDS: [&str; 22] = ["log in", "login", "log on", "sign in", "sign-in", "signin", "logga in", "logg inn", "log ind", "kirjaudu", "anmelden", "einloggen", "inloggen", "se connecter", "connexion", "iniciar sesi\u{f3}n", "acceder", "accedi", "entrar", "sign up", "continue with google", "create account"];
    for l in page.lines() {
        let t = l.trim_start_matches([' ', '-']);
        let Some((role, name)) = ["button", "link", "textbox", "heading"].iter().find_map(|r| Some((*r, t.strip_prefix(r)?.trim_start().strip_prefix('"')?.split('"').next()?))) else { continue };
        let low = name.trim().to_lowercase();
        if role == "textbox" && ["password", "l\u{f6}senord", "passwort", "mot de passe"].iter().any(|w| low.contains(w)) {
            return Some("The page asks for a password.".into());
        }
        if matches!(role, "button" | "link") && WORDS.iter().any(|w| low == *w || low.strip_prefix(w).is_some_and(|r| r.starts_with(' ') && low.len() < 40)) {
            return Some(format!("The page shows \u{201c}{}\u{201d}.", name.trim()));
        }
    }
    let (host, path) = url.split_once("://").map(|x| x.1).unwrap_or(url).split_once('/').unwrap_or((url, ""));
    let gate = ["login", "log-in", "signin", "sign-in", "sign_in", "sso"];
    let to = path.split(['?', '#']).next().unwrap_or("").to_lowercase();
    (["accounts.", "login.", "auth.", "signin."].iter().any(|h| host.starts_with(h)) || to.split('/').any(|p| gate.contains(&p))).then(|| format!("It led to a sign-in page, {}.", crate::truncate(host, 60)))
}

/// What a page's own words say about a need.
fn judge(asked: &str, signed_in: bool, s: &Seen) -> (Found, String) {
    let here = browser::host_of(&s.url).unwrap_or_default();
    let title = if s.title.trim().is_empty() { String::new() } else { format!(" The page is called \u{201c}{}\u{201d}.", crate::truncate(&crate::guard::scrub(s.title.trim()).0, 60)) };
    if browser::human_check(&format!("- Page Title: {}\n{}", s.title, s.text)) {
        return (Found::Person, format!("{here} wants to see that you're human. Only you can do that, in the agent's own browser."));
    }
    let out = signed_out(&s.url, &s.text);
    if signed_in {
        return match out {
            Some(w) => (Found::Person, format!("{w} So nobody is signed in there yet.")),
            None => (Found::Worked, format!("{here} opened with no sign-in button or password box in sight.{title}")),
        };
    }
    let led = if browser::host_of(asked).is_some_and(|h| h == here) { String::new() } else { format!(" It led to {here}.") };
    (Found::Worked, format!("{here} opened.{led}{title}{}", if out.is_some() { " Nobody is signed in, and the plan doesn't need that." } else { "" }))
}

// ------------------------------------------------------------ an agent's browser

pub struct Seen {
    pub url: String,
    pub title: String,
    pub text: String,
}

enum Ev {
    Opened,
    Page(usize, Result<Seen, String>),
    Failed(String),
}
enum Cmd {
    Again,
    Stop,
}

/// Rookery's own look at some pages in one agent's browser.
pub struct Look {
    project: u64,
    agent: u64,
    /// The trials it settles, in the order of its pages.
    pages: Vec<u64>,
    /// It stays open for the person to sign in.
    pub stays: bool,
    /// The person said they're done, and it's looking again.
    pub again: bool,
    since: Instant,
    tx: Sender<Cmd>,
    rx: Receiver<Ev>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Look {
    /// For pictures: a sign-in window that isn't really there.
    pub fn shown(project: u64, agent: u64, trial: u64) -> Look {
        let ((tx, _), (_, rx)) = (channel(), channel());
        Look { project, agent, pages: vec![trial], stays: true, again: false, since: Instant::now(), tx, rx, thread: None }
    }
    fn close(mut self) -> Option<std::thread::JoinHandle<()>> {
        let _ = self.tx.send(Cmd::Stop);
        self.thread.take()
    }
}

/// Everything going on for tries. Never saved.
#[derive(Default)]
pub struct Tries {
    pub look: Option<Look>,
    programs: Vec<(u64, u64, Receiver<(Found, String)>)>,
    /// Browsers on their way out: an agent's run waits until they're gone.
    closing: Vec<std::thread::JoinHandle<()>>,
    /// Tests: a stand-in browser server instead of the real one.
    pub server: Option<(PathBuf, Vec<String>)>,
    pub off: crate::engines::commands_off::Checks,
}

impl Drop for Tries {
    /// Rookery is quitting: no browser of ours stays behind.
    fn drop(&mut self) {
        self.closing.extend(self.look.take().and_then(Look::close));
        for t in self.closing.drain(..) {
            let _ = t.join();
        }
    }
}

fn read(b: &mut browser::Direct, url: &str, rest: Duration) -> Result<Seen, String> {
    let r = b.tool("browser_navigate", json!({"url": url}))?;
    if r.pointer("/result/isError").and_then(Value::as_bool) == Some(true) {
        let why = browser::text_of(&r.to_string());
        let why = why.lines().find(|l| l.contains("net::") || l.contains("Timeout")).unwrap_or("").trim();
        return Err(format!("It didn't open{}", if why.is_empty() { ".".into() } else { format!(": {}", crate::truncate(why, 140)) }));
    }
    // pages that build themselves need a moment
    std::thread::sleep(rest);
    let r = b.tool("browser_snapshot", json!({}))?;
    let (url, title) = browser::page_in(&r).ok_or("The browser didn't say where it landed.")?;
    Ok(Seen { url, title, text: browser::text_of(&r.to_string()) })
}

fn look(server: (PathBuf, Vec<String>), urls: Vec<String>, stays: bool, rest: Duration) -> (Sender<Cmd>, Receiver<Ev>, std::thread::JoinHandle<()>) {
    let (tx, crx) = channel::<Cmd>();
    let (etx, rx) = channel::<Ev>();
    let t = std::thread::spawn(move || {
        let mut b = match browser::Direct::open(&server.0, &server.1).and_then(|mut b| {
            let r = b.tool("browser_navigate", json!({"url": "about:blank"}))?;
            if r.pointer("/result/isError").and_then(Value::as_bool) == Some(true) { Err(crate::truncate(browser::text_of(&r.to_string()).lines().find(|l| !l.starts_with('#') && !l.trim().is_empty()).unwrap_or("no reason given"), 160)) } else { Ok(b) }
        }) {
            Ok(b) => b,
            Err(e) => {
                let _ = etx.send(Ev::Failed(e));
                return;
            }
        };
        let _ = etx.send(Ev::Opened);
        for (k, u) in urls.iter().enumerate() {
            if matches!(crx.try_recv(), Ok(Cmd::Stop)) {
                return b.close();
            }
            let _ = etx.send(Ev::Page(k, read(&mut b, u, rest)));
        }
        while stays {
            match crx.recv() {
                Ok(Cmd::Again) => {
                    let _ = etx.send(Ev::Page(0, read(&mut b, &urls[0], rest)));
                }
                _ => break,
            }
        }
        b.close();
    });
    (tx, rx, t)
}

// ------------------------------------------------------------ the app

impl App {
    /// "Claude, sonnet": agents with the same one need only one answer.
    pub(crate) fn engine_of(&self, agent: u64) -> String {
        self.agent_by_id(agent).map(|a| format!("{}/{}/{}", a.provider.label(), a.endpoint, a.model.trim())).unwrap_or_default()
    }

    /// Bring the list of tries in line with the plan and the team.
    fn sync_trials(&mut self, i: usize) {
        let mut want = self.projects.list[i].to_try();
        let p = &self.projects.list[i];
        if p.no_commands() {
            let lines = |a: u64| p.items.iter().filter(|x| x.st != St::LeftOut && (x.builder == a || (x.tester == a && !x.judge))).map(|x| x.n).collect();
            let mut who: Vec<u64> = std::iter::once(p.chief).chain(p.team.iter().map(|m| m.agent)).filter(|a| self.agent_by_id(*a).is_some_and(|a| a.provider.is_real())).collect();
            let mut seen = std::collections::HashSet::new();
            who.retain(|a| seen.insert(*a));
            // before its engine is tried, which already runs that way
            want.splice(1..1, who.into_iter().map(|a| (a, Need::CommandsOff, lines(a))));
        }
        let p = &mut self.projects.list[i];
        let same = p.trials.len() == want.len() && p.trials.iter().zip(&want).all(|(t, w)| t.agent == w.0 && t.need == w.1);
        if same {
            for (t, w) in p.trials.iter_mut().zip(want) {
                t.items = w.2;
            }
            return;
        }
        let mut old = std::mem::take(&mut p.trials);
        for (agent, need, items) in want {
            let t = match old.iter().position(|t| t.agent == agent && t.need == need) {
                Some(k) => Trial { items, ..old.remove(k) },
                None => {
                    self.seed_counter += 1;
                    Trial { id: self.seed_counter, agent, need, items, found: Found::Waiting, why: String::new(), at: 0, usd: 0.0, tokens: 0, late: false, pressed: false }
                }
            };
            self.projects.list[i].trials.push(t);
        }
        // what's being tried for someone who left
        let id = self.projects.list[i].id;
        let there = |a: u64| self.projects.list[i].trials.iter().any(|t| t.id == a);
        if self.tool_tries.look.as_ref().is_some_and(|l| l.project == id && !l.pages.iter().all(|t| there(*t))) {
            self.close_look();
        }
        if self.projects.list[i].try_job.as_ref().is_some_and(|j| !self.projects.list[i].trials.iter().any(|t| t.agent == j.agent && t.found == Found::Trying)) {
            self.drop_try_job(i);
        }
    }

    pub(crate) fn settle_trial(&mut self, project: u64, trial: u64, found: Found, why: impl Into<String>) {
        if let Some(t) = self.projects.get_mut(project).and_then(|p| p.trials.iter_mut().find(|t| t.id == trial)) {
            t.found = found;
            t.why = why.into();
            t.at = crate::mail::now_secs();
        }
    }

    fn close_look(&mut self) {
        if let Some(l) = self.tool_tries.look.take() {
            // what it hadn't got to yet starts over
            if let Some(p) = self.projects.get_mut(l.project) {
                p.trials.iter_mut().filter(|t| t.found == Found::Trying && (l.pages.contains(&t.id) || (t.agent == l.agent && t.need == Need::Browser))).for_each(|t| t.found = Found::Waiting);
            }
            self.tool_tries.closing.extend(l.close());
        }
    }
    /// A browser of ours is still closing.
    pub(crate) fn look_closing(&mut self) -> bool {
        self.tool_tries.closing.retain(|t| !t.is_finished());
        !self.tool_tries.closing.is_empty()
    }

    fn drop_try_job(&mut self, i: usize) {
        if let Some(j) = self.projects.list[i].try_job.take() {
            let used = self.job_used(j.qid);
            // stopping it needs to know whose job it is
            self.projects.list[i].try_job = Some(j.clone());
            self.stop_job(j.agent, j.qid);
            self.projects.list[i].try_job = None;
            self.count_try(i, j.agent, used);
        }
    }
    fn count_try(&mut self, i: usize, agent: u64, (usd, tokens): (f64, u64)) {
        let p = &mut self.projects.list[i];
        p.add_used(agent, usd, tokens);
        if let Some(t) = p.trials.iter_mut().find(|t| t.agent == agent && t.need == Need::Engine) {
            t.usd += usd;
            t.tokens += tokens;
        }
    }

    /// Nothing is tried any more: a new plan is on its way, or it starts.
    pub(crate) fn stop_tries(&mut self, i: usize) {
        let id = self.projects.list[i].id;
        if self.tool_tries.look.as_ref().is_some_and(|l| l.project == id) {
            self.close_look();
        }
        self.tool_tries.programs.retain(|x| x.0 != id);
        self.drop_try_job(i);
    }

    /// Move the tries of a plan that waits for its yes along.
    pub(crate) fn tick_tries(&mut self, i: usize, now: i64) {
        self.sync_trials(i);
        self.collect_engine(i, now);
        self.collect_looks();
        let id = self.projects.list[i].id;
        for t in self.projects.list[i].trials.clone().into_iter().filter(|t| t.found == Found::Waiting) {
            match &t.need {
                Need::Folder => {
                    let p = &self.projects.list[i];
                    let mut dirs = vec![p.folder.clone()];
                    dirs.extend(p.inputs.iter().filter(|x| x.may_change && x.kind == InputKind::Folder).map(|x| PathBuf::from(&x.from)));
                    match dirs.iter().try_for_each(|d| folder_try(d)) {
                        Ok(()) => self.settle_trial(id, t.id, Found::Worked, "Rookery wrote a small file there, read it back and took it away again."),
                        Err(e) => self.settle_trial(id, t.id, Found::Failed, e),
                    }
                }
                Need::Program(name) => {
                    let (tx, rx) = channel();
                    let name = name.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(program_try(&name, &std::env::var_os("PATH").unwrap_or_default()));
                    });
                    self.tool_tries.programs.push((id, t.id, rx));
                    self.set_trying(i, t.id);
                }
                Need::CommandsOff => {
                    let Some((provider, model)) = self.agent_by_id(t.agent).map(|a| (a.provider, a.model.clone())) else { continue };
                    let name = crate::engines::commands_off::Engine::of(provider).map_or("its engine", |e| e.name());
                    let looked = self.tool_tries.off.start(provider, &model);
                    let (tx, rx) = channel();
                    std::thread::spawn(move || {
                        let _ = tx.send(match looked.recv().unwrap_or_else(|_| Err("The check broke off.".into())) {
                            Ok(()) => (Found::Worked, format!("Rookery started {name} with its commands off, and it had no way to run one. It still reads, searches and edits files.")),
                            Err(why) => (Found::Failed, format!("You said no to commands, and Rookery can't make sure that {name} keeps to it. {why} It won't start here. Give its work to an agent on another engine, or allow commands.")),
                        });
                    });
                    self.tool_tries.programs.push((id, t.id, rx));
                    self.set_trying(i, t.id);
                }
                Need::Engine => self.try_engine(i, &t, now),
                Need::Browser | Need::Page { .. } => {}
            }
        }
        self.start_look(i);
        let mut done = Vec::new();
        self.tool_tries.programs.retain(|(p, t, rx)| match rx.try_recv() {
            Ok(r) => {
                done.push((*p, *t, r));
                false
            }
            Err(e) => e == std::sync::mpsc::TryRecvError::Empty,
        });
        for (p, t, (found, why)) in done {
            self.settle_trial(p, t, found, why);
        }
    }

    fn set_trying(&mut self, i: usize, trial: u64) {
        if let Some(t) = self.projects.list[i].trials.iter_mut().find(|t| t.id == trial) {
            t.found = Found::Trying;
        }
    }

    /// One short answer per engine and model: the cheapest thing that shows
    /// it works.
    fn try_engine(&mut self, i: usize, t: &Trial, now: i64) {
        let id = self.projects.list[i].id;
        let engine = self.engine_of(t.agent);
        let name = self.name_of(t.agent);
        let Some(a) = self.agent_by_id(t.agent).filter(|a| !a.archived && a.provider.is_real()) else {
            return self.settle_trial(id, t.id, Found::Failed, format!("{name} isn't on a real engine."));
        };
        let (session, key) = (a.session, a.provider.key_provider());
        if let Some(k) = key.filter(|k| !self.has_key(*k)) {
            return self.settle_trial(id, t.id, Found::Failed, format!("There's no {} key on this Mac. Add it in Settings, under Providers.", k.display()));
        }
        let p = &self.projects.list[i];
        if p.wrote == engine {
            return self.settle_trial(id, t.id, Found::Worked, format!("{} wrote this plan on the same engine and model.", self.name_of(p.chief)));
        }
        let like = p.trials.iter().find(|o| o.id != t.id && o.need == Need::Engine && o.found != Found::Waiting && self.engine_of(o.agent) == engine).cloned();
        if let Some(o) = like {
            return match o.found {
                Found::Trying => {}
                // that one waited for its agent, which says nothing about this one
                Found::Untried => self.ask_engine(i, t, session, now),
                f => self.settle_trial(id, t.id, f, format!("Same engine and model as {}. {}", self.name_of(o.agent), o.why)),
            };
        }
        self.ask_engine(i, t, session, now)
    }

    fn ask_engine(&mut self, i: usize, t: &Trial, session: SessionState, now: i64) {
        if self.projects.list[i].try_job.is_some() {
            return;
        }
        let (id, name) = (self.projects.list[i].id, self.name_of(t.agent));
        if matches!(session, SessionState::Paused | SessionState::Stopped) {
            return self.settle_trial(id, t.id, Found::Untried, format!("{name} is paused. Resume it in its room, then try again."));
        }
        let left = self.projects.list[i].max_usd - self.project_spent(&self.projects.list[i]).0;
        if self.price_known(t.agent, "") && left < TRY_USD {
            return self.settle_trial(id, t.id, Found::Untried, "A short answer could pass the limit you set.");
        }
        match self.enqueue_task_shown(t.agent, "This is a short check before a project starts, to see that you answer. Use no tools and read nothing. Reply with only the word: ready", "Project", false) {
            Ok(qid) => {
                self.flow_jobs.insert(qid, JobOut::default());
                if self.price_known(t.agent, "") {
                    self.job_budgets.insert(qid, TRY_USD.min(left));
                }
                self.projects.list[i].try_job = Some(Job { qid, agent: t.agent, kind: JobKind::Try, at: now, steps: Vec::new(), refused: Vec::new(), runs: Vec::new(), grants: Vec::new(), heard: 0 });
                self.set_trying(i, t.id);
            }
            Err(e) => self.settle_trial(id, t.id, Found::Failed, e),
        }
    }

    fn collect_engine(&mut self, i: usize, now: i64) {
        let Some(j) = self.projects.list[i].try_job.clone() else { return };
        let id = self.projects.list[i].id;
        let trial = self.projects.list[i].trials.iter().find(|t| t.agent == j.agent && t.need == Need::Engine).map(|t| t.id).unwrap_or(0);
        let name = self.name_of(j.agent);
        let Some(out) = self.ended(&j) else {
            if now - j.at > ANSWER {
                let waits = crate::project_run::in_line(self, &j) == Some(QueueState::Waiting);
                self.drop_try_job(i);
                if waits {
                    self.settle_trial(id, trial, Found::Untried, format!("{name} is busy with something else. Try again when it's done."));
                } else {
                    self.settle_trial(id, trial, Found::Failed, "It didn't answer within 3 minutes.");
                }
            }
            return;
        };
        let used = self.job_used(j.qid);
        self.projects.list[i].try_job = None;
        self.count_try(i, j.agent, used);
        let backup = self.agent_by_id(j.agent).is_some_and(|a| a.on_backup.as_ref().is_some_and(|h| h.job == j.qid));
        let (found, why) = match &out.error {
            Some(e) if e.to_lowercase().contains("budget") => (Found::Untried, format!("Even a short answer costs more than ${TRY_USD:.2} here, so Rookery stopped it.")),
            Some(e) => (Found::Failed, crate::truncate(e, 240)),
            None if out.text.trim().is_empty() => (Found::Failed, "It ended without an answer.".into()),
            None if backup => (Found::Worked, "Its own engine didn't answer, and its backup did.".into()),
            None => (Found::Worked, format!("It answered after {} seconds.", (now - j.at).max(1))),
        };
        self.settle_trial(id, trial, found, why);
    }

    /// The next agent whose browser has something to look at.
    fn start_look(&mut self, i: usize) {
        if self.tool_tries.look.is_some() || self.look_closing() {
            return;
        }
        let id = self.projects.list[i].id;
        let due: Vec<Trial> = self.projects.list[i].trials.iter().filter(|t| t.found == Found::Waiting && matches!(t.need, Need::Browser | Need::Page { .. })).cloned().collect();
        let Some(agent) = due.first().map(|t| t.agent) else { return };
        let mine: Vec<&Trial> = due.iter().filter(|t| t.agent == agent).collect();
        let name = self.name_of(agent);
        let server = match self.look_server(agent) {
            Ok(s) => s,
            Err((f, why)) => return mine.iter().for_each(|t| self.settle_trial(id, t.id, f, why.clone())),
        };
        let (asks, sites) = self.agent_by_id(agent).map(|a| (a.permission == Permission::Ask, a.browser_sites.clone())).unwrap_or_default();
        let (mut urls, mut pages) = (Vec::new(), Vec::new());
        for t in &mine {
            let Need::Page { url, .. } = &t.need else { continue };
            let host = browser::host_of(url).unwrap_or_default();
            if !public(&host) {
                self.settle_trial(id, t.id, Found::Untried, "It's an address on this Mac or your own network. Rookery only opens public pages by itself.");
            } else if asks && !t.pressed && !browser::site_allowed(&sites, &host) {
                self.settle_trial(id, t.id, Found::Untried, format!("{name} asks before it opens a new site, and {host} is new."));
            } else {
                urls.push(url.clone());
                pages.push(t.id);
            }
        }
        let opens = mine.iter().find(|t| t.need == Need::Browser).map(|t| t.id);
        if urls.is_empty() && opens.is_none() {
            return;
        }
        for t in pages.iter().chain(opens.iter()) {
            self.set_trying(i, *t);
        }
        self.begin_look(id, agent, server, urls, pages, false);
    }

    /// How this agent's browser is started, or why it can't be now.
    fn look_server(&self, agent: u64) -> Result<(PathBuf, Vec<String>), (Found, String)> {
        let name = self.name_of(agent);
        if !self.agent_by_id(agent).is_some_and(|a| a.web) {
            return Err((Found::Failed, format!("{name} has no browser.")));
        }
        if let Some(s) = &self.tool_tries.server {
            return Ok(s.clone());
        }
        if cfg!(test) || crate::demo_only() {
            return Err((Found::Untried, "There's no browser to open here.".into()));
        }
        if self.browser_runs.contains(&agent) || browser::holder(agent).is_some() {
            return Err((Found::Untried, format!("{name}'s browser window is already open. Close it, then try again.")));
        }
        match self.browser_for(agent) {
            Ok(Some(s)) => Ok((s.command, s.args)),
            Ok(None) => Err((Found::Failed, format!("{name} has no browser."))),
            Err(e) => Err((Found::Failed, e)),
        }
    }

    fn begin_look(&mut self, project: u64, agent: u64, server: (PathBuf, Vec<String>), urls: Vec<String>, pages: Vec<u64>, stays: bool) {
        let rest = if self.tool_tries.server.is_some() { Duration::ZERO } else { Duration::from_secs(3) };
        let (tx, rx, t) = look(server, urls, stays, rest);
        self.tool_tries.look = Some(Look { project, agent, pages, stays, again: false, since: Instant::now(), tx, rx, thread: Some(t) });
    }

    /// What the browsers of agents at work here wait for, for the project's
    /// own page. The card itself is the one in the agent's chat.
    pub(crate) fn note_waiting(&mut self, now: i64) {
        for i in 0..self.projects.list.len() {
            let jobs: Vec<(u64, u64, JobKind)> = self.projects.list[i].jobs().map(|j| (j.agent, j.qid, j.kind)).collect();
            let held = jobs.iter().filter(|j| self.running_job(j.0) == Some(j.1)).flat_map(|j| {
                self.browser_waits.iter().filter(|w| w.agent == j.0).map(|w| Held {
                    agent: w.agent,
                    card: w.card,
                    kind: w.kind,
                    site: w.host.clone(),
                    line: if let JobKind::Build(n) | JobKind::Test(n) = j.2 { Some(n) } else { None },
                    until: now + w.until.saturating_duration_since(Instant::now()).as_secs() as i64,
                })
            }).collect();
            self.projects.list[i].waiting = held;
        }
    }

    /// Nobody signed in in time. The agent went on without it, and the
    /// request stays on the project's page: it can still be done.
    pub(crate) fn sign_in_missed(&mut self, agent: u64, site: &str) {
        let Some(qid) = self.running_job(agent) else { return };
        let Some(id) = self.projects.of_job(qid) else { return };
        let name = self.name_of(agent);
        let Some(p) = self.projects.get_mut(id) else { return };
        let items = p.jobs().find(|j| j.qid == qid).and_then(|j| if let JobKind::Build(n) | JobKind::Test(n) = j.kind { Some(vec![n]) } else { None }).unwrap_or_default();
        p.log(format!("{name} waited for you to sign in to {site}, and went on without it. You can still sign in from the overview."));
        let Some(url) = plain_address(&format!("https://{site}/")) else { return };
        let why = "Nobody signed in while it waited.".to_string();
        if let Some(t) = p.trials.iter_mut().find(|t| t.agent == agent && matches!(&t.need, Need::Page { url: u, .. } if browser::host_of(u) == browser::host_of(&url))) {
            (t.late, t.found, t.why) = (true, Found::Person, why);
            t.items.extend(items.into_iter().filter(|n| !t.items.contains(n)).collect::<Vec<_>>());
            return;
        }
        self.seed_counter += 1;
        let t = Trial { id: self.seed_counter, agent, need: Need::Page { url, signed_in: true }, items, found: Found::Person, why, at: crate::mail::now_secs(), usd: 0.0, tokens: 0, late: true, pressed: false };
        if let Some(p) = self.projects.get_mut(id) {
            p.trials.push(t);
        }
    }
    /// The person goes on without a sign-in they missed.
    pub fn without_sign_in(&mut self, id: u64, trial: u64) {
        if self.signing_in(trial).is_some() {
            self.close_look();
        }
        if let Some(t) = self.projects.get_mut(id).and_then(|p| p.trials.iter_mut().find(|t| t.id == trial)) {
            t.late = false;
        }
    }

    pub(crate) fn collect_looks(&mut self) {
        let Some(l) = &self.tool_tries.look else { return };
        let (id, agent, stays, pages) = (l.project, l.agent, l.stays, l.pages.clone());
        let mut got = Vec::new();
        let ended = loop {
            match l.rx.try_recv() {
                Ok(e) => got.push(e),
                Err(e) => {
                    break e == std::sync::mpsc::TryRecvError::Disconnected;
                }
            }
        };
        let late = stays && l.since.elapsed() > SIGN_IN;
        let trials = self.projects.get(id).map(|p| p.trials.clone()).unwrap_or_default();
        let opens = trials.iter().find(|t| t.agent == agent && t.need == Need::Browser).map(|t| t.id).unwrap_or(0);
        let mut done = false;
        for e in got {
            match e {
                Ev::Opened => self.settle_trial(id, opens, Found::Worked, "A window of its own opened."),
                Ev::Failed(why) => {
                    self.settle_trial(id, opens, Found::Failed, format!("It didn't open: {why}"));
                    for t in &pages {
                        self.settle_trial(id, *t, Found::Failed, "Its browser didn't open.");
                    }
                    done = true;
                }
                Ev::Page(k, seen) => {
                    let Some(t) = pages.get(k).and_then(|p| trials.iter().find(|t| t.id == *p)) else { continue };
                    let Need::Page { url, signed_in } = &t.need else { continue };
                    let (found, why) = match &seen {
                        Ok(s) => judge(url, *signed_in, s),
                        Err(e) => (Found::Failed, e.clone()),
                    };
                    self.settle_trial(id, t.id, found, why);
                    if t.late && found == Found::Worked {
                        let (name, host) = (self.name_of(agent), short(url));
                        if let Some(p) = self.projects.get_mut(id) {
                            p.decided.push(format!("They signed in to {host} in {name}'s own browser."));
                            p.log(format!("{name}'s browser is signed in to {host} now."));
                            for n in &t.items {
                                if let Some(x) = p.item_mut(*n) {
                                    x.failed = false;
                                }
                            }
                        }
                    }
                    if let Some(l) = &mut self.tool_tries.look {
                        l.again = false;
                    }
                    done |= stays && found == Found::Worked;
                }
            }
        }
        if ended || done || late {
            // the last page may have come with the end
            for t in self.projects.get(id).map(|p| p.trials.clone()).unwrap_or_default().iter().filter(|t| t.found == Found::Trying && (pages.contains(&t.id) || t.id == opens)) {
                self.settle_trial(id, t.id, Found::Failed, "Its browser closed before Rookery had seen it.");
            }
            self.close_look();
        }
    }

    // ------------------------------------------------------------ what the person presses

    /// Try one again, or everything that isn't fine.
    pub fn try_again(&mut self, id: u64, trial: Option<u64>) {
        let Some(p) = self.projects.get(id) else { return };
        let engine = trial.and_then(|t| p.trials.iter().find(|x| x.id == t)).filter(|t| t.need == Need::Engine).map(|t| self.engine_of(t.agent));
        let again: Vec<u64> = p
            .trials
            .iter()
            .filter(|t| match trial {
                None => matches!(t.found, Found::Failed | Found::Person | Found::Untried),
                // agents on the same engine got the same answer
                Some(x) => t.id == x || (t.need == Need::Engine && t.found == Found::Failed && engine.as_ref().is_some_and(|e| *e == self.engine_of(t.agent))),
            })
            .map(|t| t.id)
            .collect();
        if self.tool_tries.look.as_ref().is_some_and(|l| l.project == id && l.stays) {
            self.close_look();
        }
        if let Some(p) = self.projects.get_mut(id) {
            for t in p.trials.iter_mut().filter(|t| again.contains(&t.id)) {
                t.found = Found::Waiting;
                t.pressed |= trial == Some(t.id);
            }
        }
    }

    /// What's still being tried is left untried.
    pub fn skip_tries(&mut self, id: u64) {
        let Some(i) = self.projects.list.iter().position(|p| p.id == id) else { return };
        self.stop_tries(i);
        for t in self.projects.list[i].trials.iter_mut().filter(|t| t.found.open()) {
            t.found = Found::Untried;
            t.why = "You skipped it.".into();
        }
    }

    /// The agent's own browser opens on that page, for the person to sign in.
    pub fn open_to_sign_in(&mut self, id: u64, trial: u64) -> Result<(), String> {
        let Some(t) = self.projects.get(id).and_then(|p| p.trials.iter().find(|t| t.id == trial)).cloned() else { return Ok(()) };
        let Need::Page { url, .. } = &t.need else { return Ok(()) };
        if self.tool_tries.look.is_some() || self.look_closing() {
            return Err("Another browser window is still open for a check. Give it a moment.".into());
        }
        let server = self.look_server(t.agent).map_err(|e| e.1)?;
        self.begin_look(id, t.agent, server, vec![url.clone()], vec![trial], true);
        Ok(())
    }
    /// The sign-in window that's open for this trial.
    pub fn signing_in(&self, trial: u64) -> Option<&Look> {
        self.tool_tries.look.as_ref().filter(|l| l.stays && l.pages.contains(&trial))
    }
    /// "I've signed in": Rookery looks at the page again.
    pub fn signed_in_now(&mut self, trial: u64) {
        if let Some(l) = self.tool_tries.look.as_mut().filter(|l| l.stays && l.pages.contains(&trial)) {
            l.again = l.tx.send(Cmd::Again).is_ok();
        }
    }
    pub fn leave_sign_in(&mut self) {
        if self.tool_tries.look.as_ref().is_some_and(|l| l.stays) {
            self.close_look();
        }
    }

    /// Switch the browser on for an agent that needs one here.
    pub fn give_browser(&mut self, id: u64, agent: u64) {
        if let Some(a) = self.agents.iter_mut().find(|a| a.id == agent) {
            a.web = true;
        }
        if let Some(p) = self.projects.get_mut(id) {
            p.trials.iter_mut().filter(|t| t.agent == agent && t.found != Found::Worked && matches!(t.need, Need::Browser | Need::Page { .. })).for_each(|t| t.found = Found::Waiting);
        }
    }

    // ------------------------------------------------------------ commands

    /// The person's one choice about commands in this project's folder.
    pub fn choose_commands(&mut self, id: u64, yes: bool) {
        let Some(i) = self.projects.list.iter().position(|p| p.id == id) else { return };
        let p = &mut self.projects.list[i];
        let was = p.commands;
        p.commands = yes;
        p.commands_said = Some(yes);
        if !p.state.started() {
            // what the answer asks for is in line before anyone can approve
            if !p.trials.is_empty() {
                self.sync_trials(i);
            }
            return;
        }
        let what = if yes { "commands in this project's folder, without asking each time" } else { "no commands in this project" };
        p.history.push((crate::mail::now_secs(), what.into()));
        for a in p.asks.iter_mut().filter(|a| a.answer.is_none() && matches!(&a.kind, AskKind::Allow { action, .. } if action == RUNS)) {
            a.answer = Some(if yes { "Allowed for the whole project" } else { "You said no to commands" }.into());
        }
        if yes {
            let held: Vec<u32> = p.asks.iter_mut().filter(|a| a.answer.is_none() && a.kind == AskKind::NoCommands).flat_map(|a| {
                a.answer = Some("Commands are allowed now".into());
                a.items.clone()
            }).collect();
            for n in held {
                if let Some(x) = p.item_mut(n) {
                    x.afresh();
                    x.problems.push("The person allows commands now.".into());
                }
            }
        } else if was {
            // the step in hand still could: it starts again without
            if let Some(j) = p.work_job.clone() {
                self.stop_step(i, j);
            }
        }
        self.papers(i);
    }

    /// A step ended because it needed a command, and the person said no to
    /// those. One card for every line this happens to. False: it's not that.
    pub(crate) fn no_commands(&mut self, i: usize, n: u32, agent: u64, refused: &[(String, String, String)], says: &str) -> bool {
        let p = &mut self.projects.list[i];
        if p.commands_said != Some(false) || p.commands {
            return false;
        }
        // it tried one, or it kept to the no and says what it would need
        let tried = refused.iter().find(|r| r.0 == RUNS).map(|r| r.1.clone());
        if tried.is_none() && !p.goes_without_commands(n) && !says.to_lowercase().contains("command") {
            return false;
        }
        let detail = crate::truncate(tried.as_deref().unwrap_or(if says.trim().is_empty() { "a command it doesn't name" } else { says.trim() }), 200);
        let text = p.item(n).map(|x| crate::truncate(&x.text, 90)).unwrap_or_default();
        self.held_without_commands(i, n, agent, format!("\u{201c}{text}\u{201d} needs: {detail}"));
        true
    }

    pub(crate) fn held_without_commands(&mut self, i: usize, n: u32, agent: u64, line: String) {
        let p = &mut self.projects.list[i];
        if let Some(a) = p.asks.iter_mut().find(|a| a.answer.is_none() && a.kind == AskKind::NoCommands) {
            if !a.items.contains(&n) {
                a.items.push(n);
                a.why.push_str(&format!("\n{line}"));
            }
            p.write_needs();
            return;
        }
        self.new_ask(i, Ask { id: 0, kind: AskKind::NoCommands, title: "This can't go on without commands".into(), why: format!("You said no to commands in this project, and there was no way round it here:\n{line}"), steps: Vec::new(), minutes: 0, items: vec![n], hold: false, at: 0, agent, answer: None, beside: false, wish: Wish::Do });
    }
}

/// How an engine names a refused command.
pub const RUNS: &str = "Run a command";

/// The real browser server, hidden, with an empty profile and a page served
/// on this Mac: `cargo test --release real_browser_server -- --ignored`.
#[cfg(test)]
#[test]
#[ignore]
fn the_real_browser_server_shows_whether_a_page_is_signed_in() {
    use std::io::{Read, Write};
    let dir = std::env::temp_dir().join(format!("rookery-real-look-{}", std::process::id()));
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let mut s = s;
            let mut b = [0u8; 2048];
            let n = s.read(&mut b).unwrap_or(0);
            let inside = String::from_utf8_lossy(&b[..n]).starts_with("GET /in");
            let page = if inside { "<title>Shelf</title><h1>Your shelf</h1><button>Log out</button>" } else { "<title>Shelf</title><h1>Welcome</h1><button>Log in</button>" };
            let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}", page.len());
        }
    });
    let mut s = browser::server(&browser::npx().expect("Node.js"), &dir);
    s.args.push("--headless".into());
    let at = |p: &str| format!("http://127.0.0.1:{port}/{p}");
    let (_tx, rx, t) = look((s.command, s.args), vec![at("out"), at("in"), "http://127.0.0.1:9/".into()], false, Duration::from_millis(300));
    t.join().unwrap();
    let mut found = Vec::new();
    for e in rx.try_iter() {
        match e {
            Ev::Opened => found.push((Found::Worked, "opened".to_string())),
            Ev::Failed(e) => panic!("{e}"),
            Ev::Page(_, Ok(s)) => found.push(judge(&s.url, true, &s)),
            Ev::Page(_, Err(e)) => found.push((Found::Failed, e)),
        }
    }
    println!("{found:#?}");
    assert_eq!(found.iter().map(|f| f.0).collect::<Vec<_>>(), [Found::Worked, Found::Person, Found::Worked, Found::Failed]);
    let _ = std::fs::remove_dir_all(&dir);
}
