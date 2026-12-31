// Rookery — a web browser for agents.
//
// An agent with the browser switched on gets Microsoft's Playwright MCP
// server next to Rookery's own tools: a real Chrome window the agent drives
// (open pages, read them, click, type, take screenshots) and the person can
// watch. Each agent has its own browser profile in Rookery's folder, so its
// sign-ins and cookies are its own, never the person's everyday Chrome.
//
// Rookery starts the server through itself (`rookery --browser-proxy -- npx
// …`), a small pass-through that sees every browser tool call. That's how an
// "Ask first" agent's visits to new sites wait for the person, the same way
// for Claude Code and Codex, and how Rookery knows which page each browser
// is on.
//
// Logins the person saves for an agent's browser stay in the Keychain. For a
// run they're written to a private file Playwright reads (`--secrets`), and
// the agent only ever sees their names: it types the name, Playwright types
// the value, and any value showing up on a page comes back as its name.

use std::path::{Path, PathBuf};

use serde_json::Value;

/// Pinned, so an update upstream can't change what agents can do overnight.
pub const PACKAGE: &str = "@playwright/mcp@0.0.87";
pub const SERVER_NAME: &str = "browser";

/// Browser tools that take the browser somewhere or run code in the page:
/// these wait for the person when an "Ask first" agent goes to a new site.
pub const GATED: &[&str] = &["browser_navigate", "browser_tabs", "browser_evaluate", "browser_run_code_unsafe"];

/// `npx` on this Mac, if Node.js is installed.
pub fn npx() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join("npx")).find(|p| p.is_file())
}

/// Rookery and the browser pass-through talk through two small files in the
/// agent's browser folder: "watch" (take a picture every couple of seconds
/// for the live view) and "control" (the person has the browser: hold the
/// agent's browser calls until it's gone).
pub const WATCH: &str = "watch";
pub const CONTROL: &str = "control";
/// The live view's picture, in the agent's saved files.
pub const LIVE: &str = "live.png";
/// How often the live view takes a picture.
pub const LIVE_EVERY: std::time::Duration = std::time::Duration::from_millis(1500);
/// The longest the person can hold the browser before the agent is told.
pub const CONTROL_WAIT: std::time::Duration = std::time::Duration::from_secs(30 * 60);

/// Turn one of those flags on or off for an agent.
pub fn set_flag(agent_id: u64, name: &str, on: bool) {
    let p = home(agent_id).join(name);
    if on {
        let _ = std::fs::create_dir_all(home(agent_id));
        let _ = std::fs::write(p, b"1");
    } else {
        let _ = std::fs::remove_file(p);
    }
}

#[cfg(test)]
pub fn flag(agent_id: u64, name: &str) -> bool {
    home(agent_id).join(name).exists()
}

/// The agent's browser folder, from the server's own arguments.
pub fn home_in(args: &[String]) -> Option<PathBuf> {
    let at = args.iter().position(|a| a == "--user-data-dir")?;
    Path::new(args.get(at + 1)?).parent().map(Path::to_path_buf)
}

/// Whether a page is a human check (a captcha, "verify you're human", a
/// bot wall). Those go to the person; the agent never tries to solve one.
/// Only words that a challenge itself shows count: many ordinary pages
/// mention reCAPTCHA in their footer, and those are fine to use.
pub fn human_check(page_text: &str) -> bool {
    let t = page_text.to_lowercase().replace('\u{2019}', "'");
    let title = t.lines().find_map(|l| l.trim().strip_prefix("- page title:")).unwrap_or("").trim().to_string();
    const TITLES: &[&str] = &["just a moment", "attention required", "verify you are human", "verify you're human", "are you a robot", "security check", "human verification", "captcha", "access to this page has been denied", "pardon our interruption"];
    const SAYS: &[&str] = &[
        "verify you are human",
        "verify you're human",
        "verifying you are human",
        "confirm you are a human",
        "are you a robot",
        "i'm not a robot",
        "i am not a robot",
        "hcaptcha security challenge",
        "recaptcha challenge",
        "complete the security check",
        "unusual traffic from your computer",
        "checking your browser before accessing",
        "checking if the site connection is secure",
    ];
    let named = |w: &str| title.contains(w);
    // a title that is about captchas (an article) isn't a challenge
    let article = title.split_whitespace().count() > 6;
    (TITLES.iter().any(|w| named(w)) && !article) || SAYS.iter().any(|w| t.contains(w))
}

/// Where this agent's browser keeps its profile and its saved files.
pub fn home(agent_id: u64) -> PathBuf {
    browsers_dir().join(agent_id.to_string())
}

/// All agents' browsers, in Rookery's own folder. Tests, --try and
/// pictures get a temporary one: never the person's real profiles (a real
/// Chrome window holding one made the tests depend on what was open).
pub fn browsers_dir() -> PathBuf {
    if cfg!(test) {
        return std::env::temp_dir().join(format!("rookery-test-browser-{}", std::process::id()));
    }
    if crate::demo_only() {
        return std::env::temp_dir().join("rookery-demo-browser");
    }
    crate::persist::data_dir().join("browser")
}

/// How the browser server is started for one agent.
#[derive(Clone, Debug, PartialEq)]
pub struct BrowserServer {
    pub command: PathBuf,
    pub args: Vec<String>,
}

pub fn server(npx: &Path, agent_home: &Path) -> BrowserServer {
    BrowserServer {
        command: npx.to_path_buf(),
        args: vec![
            "-y".into(),
            PACKAGE.into(),
            "--user-data-dir".into(),
            agent_home.join("profile").display().to_string(),
            "--output-dir".into(),
            agent_home.join("files").display().to_string(),
        ],
    }
}

impl BrowserServer {
    /// The same server, started through Rookery so it can watch the calls.
    pub fn through(mut self, exe: &Path) -> BrowserServer {
        let mut args = vec!["--browser-proxy".to_string(), "--".to_string(), self.command.display().to_string()];
        args.append(&mut self.args);
        BrowserServer { command: exe.to_path_buf(), args }
    }

    pub fn with_secrets(mut self, file: &Path) -> BrowserServer {
        self.args.push("--secrets".into());
        self.args.push(file.display().to_string());
        self
    }
}

// ------------------------------------------------------------------ the profile in use

/// The Chrome process holding this profile open, if one is running.
pub fn holder(agent_id: u64) -> Option<u32> {
    let lock = home(agent_id).join("profile").join("SingletonLock");
    let target = std::fs::read_link(lock).ok()?;
    let pid: u32 = target.to_string_lossy().rsplit('-').next()?.parse().ok()?;
    alive(pid).then_some(pid)
}

fn alive(pid: u32) -> bool {
    pid > 0 && unsafe { libc::kill(pid as i32, 0) == 0 }
}

/// Bring this agent's Chrome window to the front. Chrome runs once per
/// profile, so the process holding the profile is that window's app.
pub fn show_window(agent_id: u64) -> Result<(), String> {
    let pid = holder(agent_id).ok_or("Its browser window isn't open right now. It opens when the agent uses the browser.")?;
    let script = format!("ObjC.import('AppKit'); var a = $.NSRunningApplication.runningApplicationWithProcessIdentifier({pid}); a ? (a.activateWithOptions(3) ? 'ok' : 'no') : 'gone'");
    let out = std::process::Command::new("/usr/bin/osascript").args(["-l", "JavaScript", "-e", &script]).output().map_err(|e| e.to_string())?;
    match String::from_utf8_lossy(&out.stdout).trim() {
        "ok" => Ok(()),
        "gone" => Err("Its browser window just closed.".into()),
        _ => Err("macOS didn't bring the window forward. Click Chrome in the Dock.".into()),
    }
}

/// Delete the agent's browser profile: its sign-ins and cookies.
pub fn clear_profile(agent_id: u64) -> Result<(), String> {
    if holder(agent_id).is_some() {
        return Err("Its browser is open. Stop the agent's run (or close the window) first.".into());
    }
    let p = home(agent_id).join("profile");
    if p.exists() {
        std::fs::remove_dir_all(&p).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// The newest screenshot the agent's browser saved, if any.
pub fn last_screenshot(agent_id: u64) -> Option<PathBuf> {
    let dir = home(agent_id).join("files");
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("png") || x.eq_ignore_ascii_case("jpeg") || x.eq_ignore_ascii_case("jpg")))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .max_by_key(|(t, _)| *t)
        .map(|(_, p)| p)
}

// ------------------------------------------------------------------ pages and sites

/// The page a browser tool answer reports ("- Page URL: …", "- Page Title: …").
pub fn page_in(v: &Value) -> Option<(String, String)> {
    match v {
        Value::String(s) if s.contains("Page URL: ") => {
            let field = |k: &str| s.lines().find_map(|l| l.trim_start_matches(['-', ' ']).strip_prefix(k).map(|x| x.trim().to_string()));
            Some((field("Page URL: ")?, field("Page Title: ").unwrap_or_default()))
        }
        Value::Array(a) => a.iter().rev().find_map(page_in),
        Value::Object(o) => o.values().find_map(page_in),
        _ => None,
    }
}

/// The host a URL goes to, lowercased, without `www.` or a port.
pub fn host_of(url: &str) -> Option<String> {
    let u = url.trim();
    let rest = match u.split_once("://") {
        Some((scheme, rest)) => {
            let s = scheme.to_lowercase();
            if s != "http" && s != "https" {
                return None;
            }
            rest
        }
        None => {
            // "javascript:…", "mailto:…": a scheme, not a host (a port is digits).
            if let Some((pre, post)) = u.split_once(':') {
                if !pre.is_empty() && pre.chars().all(|c| c.is_ascii_alphabetic()) && !post.starts_with(|c: char| c.is_ascii_digit()) {
                    return None;
                }
            }
            u
        }
    };
    let host = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?;
    let host = if host.starts_with('[') { host.split(']').next()?.trim_start_matches('[') } else { host.split(':').next()? };
    let host = host.trim_end_matches('.').to_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host).to_string();
    (!host.is_empty() && !host.contains(' ')).then_some(host)
}

/// Pages that never leave the machine or the browser.
fn local_url(url: &str) -> bool {
    let u = url.trim().to_lowercase();
    u.is_empty() || u.starts_with("about:")
}

/// Whether a site list covers this host: the host itself, or any part of a
/// domain on the list ("github.com" covers "gist.github.com").
pub fn site_allowed(sites: &[String], host: &str) -> bool {
    sites.iter().any(|s| {
        let s = s.trim().trim_start_matches("*.").to_lowercase();
        let s = s.strip_prefix("www.").unwrap_or(&s);
        !s.is_empty() && (host == s || host.ends_with(&format!(".{s}")))
    })
}

/// What a gated browser call wants to do, for an "Ask first" agent.
#[derive(Debug, PartialEq)]
pub enum Visit {
    /// Nothing to ask (a tab list, a blank tab).
    Fine,
    /// Go to this site.
    Site { host: String, url: String },
    /// Run code inside the page.
    Code(String),
    /// An address it can't read: refuse.
    Bad(String),
}

pub fn visit(tool: &str, args: &Value) -> Visit {
    let s = |k: &str| args.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string();
    let url = match tool {
        "browser_navigate" => s("url"),
        "browser_tabs" if s("action") == "new" => s("url"),
        "browser_tabs" => return Visit::Fine,
        "browser_evaluate" => return Visit::Code(crate::model::shorten(&s("function"), 160)),
        "browser_run_code_unsafe" => return Visit::Code(crate::model::shorten(&s("code"), 160)),
        _ => return Visit::Fine,
    };
    if local_url(&url) {
        return Visit::Fine;
    }
    match host_of(&url) {
        Some(host) => Visit::Site { host, url },
        None => Visit::Bad(format!("Rookery can't tell which site {url} is, so it didn't open it. Use a full https:// address.")),
    }
}

// ------------------------------------------------------------------ saved logins

/// A login's name, as the agent types it: letters, digits and _.
pub fn check_login_name(name: &str) -> Result<String, String> {
    let n = name.trim().to_uppercase().replace([' ', '-'], "_");
    if n.is_empty() || n.len() > 40 || !n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') || n.starts_with(|c: char| c.is_ascii_digit()) {
        return Err("Name it with letters, digits and _ (like SHOP_PASSWORD).".into());
    }
    Ok(n)
}

/// One `NAME=value` line in the dotenv form Playwright reads, quoted so the
/// value comes back exactly.
pub fn dotenv_line(name: &str, value: &str) -> Result<String, String> {
    if value.contains('\n') || value.contains('\r') {
        return Err("A login value can't have line breaks.".into());
    }
    let q = if !value.contains('\'') {
        '\''
    } else if !value.contains('`') {
        '`'
    } else {
        return Err("A login value can't have both ' and ` in it.".into());
    };
    Ok(format!("{name}={q}{value}{q}\n"))
}

/// The private folder run-time login files live in.
pub fn secrets_dir() -> PathBuf {
    std::env::temp_dir().join("rookery-logins")
}

/// Write the logins for one run to a file only this user can read.
pub fn write_secrets(agent_id: u64, logins: &[(String, String)]) -> Result<PathBuf, String> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let dir = secrets_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
    let path = dir.join(format!("agent-{agent_id}.env"));
    let _ = std::fs::remove_file(&path);
    let mut body = String::new();
    for (n, v) in logins {
        body.push_str(&dotenv_line(n, v)?);
    }
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).map_err(|e| e.to_string())?;
    f.write_all(body.as_bytes()).map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn remove_secrets(agent_id: u64) {
    let _ = std::fs::remove_file(secrets_dir().join(format!("agent-{agent_id}.env")));
}

/// After a crash: no run is going yet, so every login file is a leftover.
pub fn remove_all_secrets() {
    let _ = std::fs::remove_dir_all(secrets_dir());
}

// ------------------------------------------------------------------ Rookery's own hand

/// Rookery's own connection to an agent's browser server, with no engine in
/// between: for recording a task, and for trying a page before a project.
pub struct Direct {
    child: std::process::Child,
    input: Option<std::process::ChildStdin>,
    lines: std::sync::mpsc::Receiver<String>,
    n: u64,
}

impl Direct {
    pub fn open(command: &Path, args: &[String]) -> Result<Direct, String> {
        use std::io::BufRead;
        use std::process::{Command, Stdio};
        let mut child = Command::new(command).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| format!("The agent's browser didn't start: {e}"))?;
        let input = child.stdin.take();
        let (tx, lines) = std::sync::mpsc::channel::<String>();
        if let Some(out) = child.stdout.take() {
            std::thread::spawn(move || {
                for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                    if tx.send(line).is_err() {
                        break;
                    }
                }
            });
        }
        let mut d = Direct { child, input, lines, n: 0 };
        d.call("initialize", serde_json::json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "rookery", "version": env!("CARGO_PKG_VERSION")}}), std::time::Duration::from_secs(90))?;
        d.send(&serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))?;
        Ok(d)
    }

    fn send(&mut self, msg: &Value) -> Result<(), String> {
        let input = self.input.as_mut().ok_or("The browser closed.")?;
        writeln!(input, "{msg}").map_err(|_| "The browser closed.".to_string())
    }

    fn call(&mut self, method: &str, params: Value, wait: std::time::Duration) -> Result<Value, String> {
        self.n += 1;
        let n = self.n;
        self.send(&serde_json::json!({"jsonrpc": "2.0", "id": n, "method": method, "params": params}))?;
        let until = std::time::Instant::now() + wait;
        loop {
            let left = until.saturating_duration_since(std::time::Instant::now());
            match self.lines.recv_timeout(left) {
                Ok(line) => {
                    let v: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
                    if v.get("id").and_then(Value::as_u64) == Some(n) {
                        return Ok(v);
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => return Err("The browser didn't answer in time.".into()),
                Err(_) => return Err("The browser closed.".into()),
            }
        }
    }

    pub fn tool(&mut self, name: &str, args: Value) -> Result<Value, String> {
        self.call("tools/call", serde_json::json!({"name": name, "arguments": args}), std::time::Duration::from_secs(60))
    }

    pub fn gone(&mut self) -> bool {
        child_gone(&mut self.child)
    }

    /// Let it close by itself, then make sure.
    pub fn close(mut self) {
        self.input = None;
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < until && !self.gone() {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
}

impl Drop for Direct {
    fn drop(&mut self) {
        self.input = None;
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// ------------------------------------------------------------------ the proxy

/// `rookery --browser-proxy -- <command> <args…>`: start the browser server
/// and pass its MCP messages through, asking Rookery about gated calls and
/// telling it which page the browser is on.
pub fn run_proxy(command: &[String]) -> i32 {
    let socket = std::env::var(crate::bridge::ENV_SOCKET).unwrap_or_default();
    let token = std::env::var(crate::bridge::ENV_TOKEN).unwrap_or_default();
    let out: Shared = std::sync::Arc::new(std::sync::Mutex::new(Box::new(std::io::stdout())));
    proxy(command, std::io::stdin().lock(), out, &socket, &token)
}

type Shared = std::sync::Arc<std::sync::Mutex<Box<dyn std::io::Write + Send>>>;

fn write_line(to: &Shared, line: &str) {
    let mut o = to.lock().unwrap();
    let _ = writeln!(o, "{line}");
    let _ = o.flush();
}

use std::io::Write as _;

/// A screenshot answer without its image, when the call was one we noted.
fn without_images(line: &str, shots: &std::sync::Mutex<std::collections::HashSet<String>>) -> String {
    let Ok(mut v) = serde_json::from_str::<Value>(line) else { return line.to_string() };
    let Some(id) = v.get("id").map(|i| i.to_string()) else { return line.to_string() };
    if !shots.lock().unwrap().remove(&id) {
        return line.to_string();
    }
    if let Some(content) = v.pointer_mut("/result/content").and_then(Value::as_array_mut) {
        content.retain(|c| c.get("type").and_then(Value::as_str) != Some("image"));
        content.push(serde_json::json!({"type": "text", "text": "The screenshot is saved for the person. You don't see it in this run, because it uses saved logins and a picture could show one. Use browser_snapshot to read the page."}));
    }
    v.to_string()
}

/// The text of a tool answer (its page snapshot, title and address).
pub fn text_of(line: &str) -> String {
    let Ok(v) = serde_json::from_str::<Value>(line) else { return String::new() };
    v.pointer("/result/content").and_then(Value::as_array).map(|c| c.iter().filter_map(|x| x.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join("\n")).unwrap_or_default()
}

/// Requests the pass-through makes to the browser server itself.
#[derive(Clone, Default)]
struct Own {
    waiting: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, std::sync::mpsc::Sender<String>>>>,
    next: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

impl Own {
    /// Call a browser tool and wait for its answer line (up to a minute).
    fn call(&self, to: &Shared, tool: &str, args: Value) -> Option<String> {
        let n = self.next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let id = Value::String(format!("rookery-{n}"));
        let (tx, rx) = std::sync::mpsc::channel();
        self.waiting.lock().unwrap().insert(id.to_string(), tx);
        write_line(to, &serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": tool, "arguments": args}}).to_string());
        rx.recv_timeout(std::time::Duration::from_secs(60)).ok()
    }
}

fn child_gone(child: &mut std::process::Child) -> bool {
    matches!(child.try_wait(), Ok(Some(_)))
}

fn refusal(id: Value, why: &str) -> String {
    serde_json::json!({"jsonrpc": "2.0", "id": id, "result": {"content": [{"type": "text", "text": why}], "isError": true}}).to_string()
}

pub fn proxy(command: &[String], input: impl std::io::BufRead, out: Shared, socket: &str, token: &str) -> i32 {
    use std::io::{BufRead, BufReader};
    let Some((program, args)) = command.split_first() else { return 2 };
    let mut child = match std::process::Command::new(program).args(args).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("rookery: couldn't start the browser server: {e}");
            return 1;
        }
    };
    let to_child: Shared = std::sync::Arc::new(std::sync::Mutex::new(Box::new(child.stdin.take().expect("piped"))));
    let child_out = child.stdout.take();
    // With saved logins, a screenshot could show a typed value as pixels,
    // which the text redaction can't catch: the picture is kept for the
    // person, and the agent gets a line saying so instead of the image.
    let logins = args.iter().any(|a| a == "--secrets");
    let home = home_in(args);
    // a page is open (so a picture won't start a browser by itself)
    let opened = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let shots: std::sync::Arc<std::sync::Mutex<std::collections::HashSet<String>>> = Default::default();
    let shots2 = shots.clone();
    // Rookery's own requests to the server (going back to a blank page,
    // going on after an OK), and where their answers go.
    let own: Own = Default::default();
    let checks: std::sync::Arc<std::sync::Mutex<Vec<std::thread::JoinHandle<()>>>> = Default::default();
    // Requests sent on that haven't been answered yet, so none is cut off
    // when the engine closes its side.
    let open: std::sync::Arc<std::sync::Mutex<std::collections::HashSet<String>>> = Default::default();
    let open2 = open.clone();
    let (s2, t2, o2, own2, to2, checks2) = (socket.to_string(), token.to_string(), out.clone(), own.clone(), to_child.clone(), checks.clone());
    let opened2 = opened.clone();
    // The live view: a picture every couple of seconds while the person
    // watches. Rookery's own call: its answer never goes to the agent.
    let live = home.clone().map(|h| {
        let (own, to, opened, done) = (own.clone(), to_child.clone(), opened.clone(), done.clone());
        std::thread::spawn(move || {
            while !done.load(std::sync::atomic::Ordering::SeqCst) {
                std::thread::sleep(LIVE_EVERY);
                if opened.load(std::sync::atomic::Ordering::SeqCst) && h.join(WATCH).exists() {
                    // a full path: a bare name lands in the agent's working folder
                    let file = h.join("files").join(LIVE).display().to_string();
                    let _ = own.call(&to, "browser_take_screenshot", serde_json::json!({"type": "png", "filename": file}));
                }
            }
        })
    });
    let pump = std::thread::spawn(move || {
        let Some(co) = child_out else { return };
        for line in BufReader::new(co).lines().map_while(Result::ok) {
            if !own2.waiting.lock().unwrap().is_empty() {
                let id = serde_json::from_str::<Value>(&line).ok().and_then(|v| v.get("id").map(|i| i.to_string()));
                if let Some(tx) = id.and_then(|id| own2.waiting.lock().unwrap().remove(&id)) {
                    let _ = tx.send(line);
                    continue;
                }
            }
            let line = if logins && !shots2.lock().unwrap().is_empty() { without_images(&line, &shots2) } else { line };
            let page = if line.contains("Page URL: ") { serde_json::from_str::<Value>(&line).ok().as_ref().and_then(page_in) } else { None };
            if page.as_ref().is_some_and(|(u, _)| u != "about:blank") {
                opened2.store(true, std::sync::atomic::Ordering::SeqCst);
            }
            // A human check: hand it to the person, never to the agent.
            if page.is_some() && human_check(&text_of(&line)) {
                let answered = serde_json::from_str::<Value>(&line).ok().and_then(|v| v.get("id").cloned()).unwrap_or(Value::Null);
                let (s, t, o, own, to, open3) = (s2.clone(), t2.clone(), o2.clone(), own2.clone(), to2.clone(), open2.clone());
                let (url, title) = page.clone().unwrap_or_default();
                checks2.lock().unwrap().push(std::thread::spawn(move || {
                    let _ = crate::bridge::forward(&s, &t, "browser_page", &serde_json::json!({"url": url, "title": title}));
                    let said = crate::bridge::forward(&s, &t, "browser_human_check", &serde_json::json!({"url": url}));
                    let answer = match said {
                        Ok(_) => match own.call(&to, "browser_snapshot", serde_json::json!({})) {
                            // handed back, but the check is still there: nobody got past it
                            Some(again) if human_check(&text_of(&again)) => refusal(answered.clone(), "The person handed the browser back, but the page still shows the human check, so nobody got past it. Don't try to solve it or get around it: carry on without this site, or say what's left."),
                            Some(again) => {
                                let mut v: Value = serde_json::from_str(&again).unwrap_or(Value::Null);
                                if let Some(c) = v.pointer_mut("/result/content").and_then(Value::as_array_mut) {
                                    c.insert(0, serde_json::json!({"type": "text", "text": "That page was a human check (a captcha or \"verify you're human\"). The person dealt with it and handed the browser back. This is the page now:"}));
                                }
                                v["id"] = answered.clone();
                                v.to_string()
                            }
                            None => refusal(answered.clone(), "The person dealt with a human check and handed the browser back, but it didn't answer. Take a browser_snapshot."),
                        },
                        Err(why) => refusal(answered.clone(), &format!("That page is a human check (a captcha or \"verify you're human\"). You must never try to solve one or get around it. {why}")),
                    };
                    write_line(&o, &answer);
                    open3.lock().unwrap().remove(&answered.to_string());
                }));
                continue;
            }
            let answered = serde_json::from_str::<Value>(&line).ok().and_then(|v| v.get("id").map(|i| i.to_string()));
            let Some((url, title)) = page else {
                write_line(&o2, &line);
                if let Some(id) = answered {
                    open2.lock().unwrap().remove(&id);
                }
                continue;
            };
            let open3 = open2.clone();
            // Tell Rookery where the browser is now. For an "Ask first"
            // agent that landed somewhere new (a click, a form, a redirect),
            // it answers "ask": go back to a blank page and wait for the person.
            let (s, t, o, own, to) = (s2.clone(), t2.clone(), o2.clone(), own2.clone(), to2.clone());
            checks2.lock().unwrap().push(std::thread::spawn(move || {
                let landed = crate::bridge::forward(&s, &t, "browser_page", &serde_json::json!({"url": url, "title": title}));
                let done = |o: &Shared, l: &str| {
                    write_line(o, l);
                    if let Some(id) = &answered {
                        open3.lock().unwrap().remove(id);
                    }
                };
                if landed.as_deref() != Ok("ask") {
                    done(&o, &line);
                    return;
                }
                let id = serde_json::from_str::<Value>(&line).ok().and_then(|v| v.get("id").cloned()).unwrap_or(Value::Null);
                let _ = own.call(&to, "browser_navigate", serde_json::json!({"url": "about:blank"}));
                let _ = crate::bridge::forward(&s, &t, "browser_page", &serde_json::json!({"url": "about:blank", "title": ""}));
                let answer = match crate::bridge::forward(&s, &t, "browser_gate", &serde_json::json!({"tool": "browser_navigate", "args": {"url": url}, "landed": true})) {
                    Ok(_) => match own.call(&to, "browser_navigate", serde_json::json!({"url": url})) {
                        Some(again) => {
                            let mut v: Value = serde_json::from_str(&again).unwrap_or(Value::Null);
                            if let Some((u, ti)) = page_in(&v) {
                                let _ = crate::bridge::forward(&s, &t, "browser_page", &serde_json::json!({"url": u, "title": ti}));
                            }
                            v["id"] = id;
                            v.to_string()
                        }
                        None => refusal(id, "The person allowed it, but the browser didn't answer when going back there."),
                    },
                    Err(why) => refusal(id, &format!("That led to {url}, which isn't on your list of sites. {why} The browser is on a blank page now.")),
                };
                done(&o, &answer);
            }));
        }
    });
    let mut asks = Vec::new();
    for line in input.lines().map_while(Result::ok) {
        let msg: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
        let name = msg.pointer("/params/name").and_then(Value::as_str).unwrap_or("").to_string();
        if logins && name == "browser_take_screenshot" {
            if let Some(id) = msg.get("id") {
                shots.lock().unwrap().insert(id.to_string());
            }
        }
        if let Some(id) = msg.get("id") {
            if msg.get("method").is_some() {
                open.lock().unwrap().insert(id.to_string());
            }
        }
        // The person has the browser: the agent's browser calls wait.
        if msg.get("method").and_then(Value::as_str) == Some("tools/call") && home.as_ref().is_some_and(|h| h.join(CONTROL).exists()) {
            let (h, o, op) = (home.clone().unwrap_or_default(), out.clone(), open.clone());
            asks.push(std::thread::spawn(move || {
                let id = msg.get("id").cloned().unwrap_or(Value::Null);
                let until = std::time::Instant::now() + CONTROL_WAIT;
                while h.join(CONTROL).exists() && std::time::Instant::now() < until {
                    std::thread::sleep(std::time::Duration::from_millis(250));
                }
                let said = if h.join(CONTROL).exists() {
                    refusal(id.clone(), "The person still has the browser. Don't use it for now; carry on without it or say what's left.")
                } else {
                    serde_json::json!({"jsonrpc": "2.0", "id": id, "result": {"content": [{"type": "text", "text": "The person took over your browser for a while and has handed it back. That call didn't run. The page may not be where you left it: take a browser_snapshot, then go on."}]}}).to_string()
                };
                write_line(&o, &said);
                op.lock().unwrap().remove(&id.to_string());
            }));
            continue;
        }
        // Trying a taught skill (every action asks) or an agent with taught
        // skills (paying, sending, deleting, publishing ask): Rookery sees
        // every action, not only the ones that go somewhere.
        let careful = home.as_ref().is_some_and(|h| h.join(crate::showme::CAREFUL).exists());
        let gated = GATED.contains(&name.as_str()) || (careful && name.starts_with("browser_") && !crate::showme::LOOKS.contains(&name.as_str()));
        if msg.get("method").and_then(Value::as_str) != Some("tools/call") || !gated {
            write_line(&to_child, &line);
            continue;
        }
        // Ask Rookery first; other calls keep flowing meanwhile.
        let (s, t, to, o, op, own3) = (socket.to_string(), token.to_string(), to_child.clone(), out.clone(), open.clone(), own.clone());
        asks.push(std::thread::spawn(move || {
            let mut args = msg.pointer("/params/arguments").cloned().unwrap_or(Value::Null);
            // the element's real name on the page, not only the agent's words for it
            if careful {
                if let Some(r) = args.get("ref").and_then(Value::as_str).filter(|r| !r.is_empty() && r.len() < 40 && r.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')) {
                    let code = format!("async (page) => {{ try {{ return await page.locator('aria-ref={r}').evaluate(e => String(e.getAttribute('aria-label') || e.innerText || e.value || e.getAttribute('title') || '').replace(/\\s+/g, ' ').trim().slice(0, 120), null, {{ timeout: 2000 }}); }} catch (_) {{ return ''; }} }}");
                    if let Some(answer) = own3.call(&to, "browser_run_code_unsafe", serde_json::json!({"code": code})) {
                        if let Ok(Value::String(n)) = serde_json::from_str::<Value>(&answer).map_err(|_| ()).and_then(|v| crate::showme::result_of(&v).map_err(|_| ())) {
                            args["_name"] = Value::String(n);
                        }
                    }
                }
            }
            match crate::bridge::forward(&s, &t, "browser_gate", &serde_json::json!({"tool": name, "args": args})) {
                Ok(_) => write_line(&to, &line),
                Err(why) => {
                    write_line(&o, &refusal(msg.get("id").cloned().unwrap_or(Value::Null), &why));
                    if let Some(id) = msg.get("id") {
                        op.lock().unwrap().remove(&id.to_string());
                    }
                }
            }
        }));
    }
    for a in asks {
        let _ = a.join();
    }
    // Let what's still on its way finish (a card can take minutes).
    let until = std::time::Instant::now() + crate::bridge::GATE_WAIT + std::time::Duration::from_secs(60);
    while !open.lock().unwrap().is_empty() && std::time::Instant::now() < until && !child_gone(&mut child) {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let pending: Vec<_> = checks.lock().unwrap().drain(..).collect();
    for c in pending {
        let _ = c.join();
    }
    done.store(true, std::sync::atomic::Ordering::SeqCst);
    if let Some(l) = live {
        let _ = l.join();
    }
    // Closing the server's stdin makes it exit.
    *to_child.lock().unwrap() = Box::new(std::io::sink());
    let _ = pump.join();
    child.wait().ok().and_then(|s| s.code()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn hosts_and_site_lists() {
        assert_eq!(host_of("https://www.Example.com:8443/a?b#c").as_deref(), Some("example.com"));
        assert_eq!(host_of("http://user:pw@shop.test/x").as_deref(), Some("shop.test"));
        assert_eq!(host_of("github.com/foo").as_deref(), Some("github.com"));
        assert_eq!(host_of("http://[::1]:3000/").as_deref(), Some("::1"));
        assert_eq!(host_of("file:///etc/passwd"), None);
        assert_eq!(host_of("javascript:alert(1)"), None);
        let list = vec!["github.com".to_string(), "*.example.org".into()];
        assert!(site_allowed(&list, "github.com") && site_allowed(&list, "gist.github.com"));
        assert!(site_allowed(&list, "docs.example.org"));
        assert!(!site_allowed(&list, "notgithub.com") && !site_allowed(&list, "github.com.evil.io"));
    }

    #[test]
    fn which_calls_go_somewhere() {
        assert_eq!(visit("browser_navigate", &json!({"url": "https://news.site/x"})), Visit::Site { host: "news.site".into(), url: "https://news.site/x".into() });
        assert_eq!(visit("browser_tabs", &json!({"action": "list"})), Visit::Fine);
        assert_eq!(visit("browser_tabs", &json!({"action": "new"})), Visit::Fine);
        assert!(matches!(visit("browser_tabs", &json!({"action": "new", "url": "https://a.io"})), Visit::Site { .. }));
        assert!(matches!(visit("browser_evaluate", &json!({"function": "() => location.href='https://x.io'"})), Visit::Code(_)));
        assert!(matches!(visit("browser_navigate", &json!({"url": "file:///Users/d/.ssh/id_rsa"})), Visit::Bad(_)));
        assert_eq!(visit("browser_navigate", &json!({"url": "about:blank"})), Visit::Fine);
        assert_eq!(visit("browser_click", &json!({})), Visit::Fine);
    }

    #[test]
    fn the_page_is_read_from_a_tool_answer() {
        let line = json!({"jsonrpc": "2.0", "id": 3, "result": {"content": [{"type": "text", "text": "### Page\n- Page URL: https://example.com/\n- Page Title: Example Domain\n### Snapshot"}]}});
        assert_eq!(page_in(&line), Some(("https://example.com/".into(), "Example Domain".into())));
        assert_eq!(page_in(&json!({"result": {"content": []}})), None);
    }

    #[test]
    fn logins_are_written_privately_and_quoted_exactly() {
        assert_eq!(check_login_name("shop password").unwrap(), "SHOP_PASSWORD");
        assert!(check_login_name("1abc").is_err() && check_login_name("a=b").is_err());
        assert_eq!(dotenv_line("A", "p@ss \"w\" #1").unwrap(), "A='p@ss \"w\" #1'\n");
        assert_eq!(dotenv_line("A", "it's").unwrap(), "A=`it's`\n");
        assert!(dotenv_line("A", "a'`b").is_err() && dotenv_line("A", "a\nb").is_err());
        let p = write_secrets(999_001, &[("SITE_PASSWORD".into(), "hunter2!".into())]).unwrap();
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::metadata(secrets_dir()).unwrap().permissions().mode() & 0o777, 0o700);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "SITE_PASSWORD='hunter2!'\n");
        remove_secrets(999_001);
        assert!(!p.exists());
    }

    #[test]
    fn the_server_starts_through_rookery_with_its_logins() {
        let s = server("/usr/bin/npx".as_ref(), "/b/7".as_ref()).through("/A/rookery".as_ref()).with_secrets("/t/agent-7.env".as_ref());
        assert_eq!(s.command, PathBuf::from("/A/rookery"));
        assert_eq!(&s.args[..4], &["--browser-proxy", "--", "/usr/bin/npx", "-y"]);
        assert_eq!(&s.args[s.args.len() - 2..], &["--secrets", "/t/agent-7.env"]);
    }

    #[test]
    fn with_saved_logins_the_agent_never_gets_a_screenshot_image() {
        let shots = std::sync::Mutex::new(std::collections::HashSet::from(["7".to_string()]));
        let line = json!({"jsonrpc": "2.0", "id": 7, "result": {"content": [{"type": "text", "text": "Took it"}, {"type": "image", "data": "iVBOR", "mimeType": "image/png"}]}}).to_string();
        let out: Value = serde_json::from_str(&without_images(&line, &shots)).unwrap();
        let c = out["result"]["content"].as_array().unwrap();
        assert!(c.iter().all(|x| x["type"] != "image") && c.len() == 2);
        assert!(shots.lock().unwrap().is_empty());
        // Another call's answer passes untouched.
        let other = json!({"id": 8, "result": {"content": [{"type": "image", "data": "x"}]}}).to_string();
        assert_eq!(without_images(&other, &shots), other);
    }

    /// Input that ends only after a pause, so the pass-through stays up.
    struct Slow(std::io::Cursor<Vec<u8>>, std::time::Duration, bool);
    impl std::io::Read for Slow {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            let n = self.0.read(b)?;
            if n == 0 && !self.2 {
                self.2 = true;
                std::thread::sleep(self.1);
            }
            Ok(n)
        }
    }

    struct Sink(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
    impl std::io::Write for Sink {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// A stand-in browser server: a page with a human check on it when the
    /// call mentions "captcha", else a plain page.
    fn stand_in(dir: &Path) -> PathBuf {
        let server = dir.join("server.sh");
        std::fs::write(&server, concat!(
            "#!/bin/sh\n",
            "while IFS= read -r l; do\n",
            "  id=$(printf '%s' \"$l\" | sed -E 's/.*\"id\":(\"[^\"]*\"|[0-9]+).*/\\1/')\n",
            "  case \"$l\" in *captcha*) u=https://captcha.test/; t='Just a moment...'; b='Verify you are human by completing the action below.';; *) u=https://ok.test/; t=Fine; b='Plain page';; esac\n",
            "  printf '{\"jsonrpc\":\"2.0\",\"id\":%s,\"result\":{\"content\":[{\"type\":\"text\",\"text\":\"### Page\\\\n- Page URL: %s\\\\n- Page Title: %s\\\\n%s\"}]}}\\n' \"$id\" \"$u\" \"$t\" \"$b\"\n",
            "  printf '%s\\n' \"$l\" >> \"$0.log\"\n",
            "done\n"
        )).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&server, std::fs::Permissions::from_mode(0o755)).unwrap();
        server
    }

    #[test]
    fn a_human_check_goes_to_the_person_and_the_live_view_never_reaches_the_agent() {
        // real challenge pages
        for page in [
            "- Page URL: https://shop.test/\n- Page Title: Just a moment...\n- generic: Verifying you are human. This may take a few seconds.",
            "- Page Title: Attention Required! | Cloudflare\n- heading \"Sorry, you have been blocked\"",
            "- Page Title: shop.test\n- iframe \"Widget containing checkbox for hCaptcha security challenge\"",
            "- Page Title: Sign up\n- checkbox \"I'm not a robot\"\n- link \"Privacy\"",
            "- Page Title: Access to this page has been denied\n- text: Press & Hold to confirm you are a human (and not a bot).",
            "- Page Title: Please verify you’re human",
            "Our systems have detected unusual traffic from your computer network.",
        ] {
            assert!(human_check(page), "{page}");
        }
        // ordinary pages that only mention one
        for page in [
            "- Page Title: Candle shop\nWelcome in",
            "- Page Title: Contact us\n- textbox \"Email\"\n- text: This site is protected by reCAPTCHA and the Google Privacy Policy and Terms of Service apply.",
            "- Page Title: How CAPTCHAs work, and why hCaptcha replaced reCAPTCHA",
            "- Page Title: Voice memos\n- text: Press and hold the button to record.",
        ] {
            assert!(!human_check(page), "{page}");
        }
        let dir = std::env::temp_dir().join(format!("rookery-human-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("agent")).unwrap();
        std::fs::write(dir.join("agent").join(WATCH), "1").unwrap();
        let sock = dir.join("b.sock");
        let bridge = crate::bridge::Bridge::start_at(&sock).unwrap();
        let server = stand_in(&dir);
        let input = [
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"browser_navigate","arguments":{"url":"https://ok.test/"}}}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"browser_navigate","arguments":{"url":"https://captcha.test/"}}}"#,
        ]
        .join("\n");
        let buf: std::sync::Arc<std::sync::Mutex<Vec<u8>>> = Default::default();
        let out: Shared = std::sync::Arc::new(std::sync::Mutex::new(Box::new(Sink(buf.clone()))));
        let (s, profile) = (sock.display().to_string(), dir.join("agent").join("profile").display().to_string());
        let cmd = vec![server.display().to_string(), "--user-data-dir".into(), profile];
        let slow = std::io::BufReader::new(Slow(std::io::Cursor::new(input.into_bytes()), std::time::Duration::from_millis(4000), false));
        let t = std::thread::spawn(move || proxy(&cmd, slow, out, &s, "tok"));
        let mut checks = Vec::new();
        let start = std::time::Instant::now();
        while !t.is_finished() && start.elapsed() < std::time::Duration::from_secs(15) {
            for c in bridge.drain() {
                match c.tool.as_str() {
                    "browser_human_check" => {
                        checks.push(c.args["url"].as_str().unwrap_or("").to_string());
                        c.answer(Ok("handed back".into()));
                    }
                    _ => c.answer(Ok("allow".into())),
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        t.join().unwrap();
        assert_eq!(checks, vec!["https://captcha.test/"]);
        let text = String::from_utf8(buf.lock().unwrap().clone()).unwrap();
        let lines: Vec<Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(lines.len(), 2, "only the agent's own two answers: {text}");
        let two = lines.iter().find(|v| v["id"] == 2).unwrap();
        let said = two["result"]["content"][0]["text"].as_str().unwrap();
        assert!(said.contains("human check") && said.contains("handed the browser back"), "{two}");
        assert!(!two.to_string().contains("Verify you are human"), "the agent never reads the check itself");
        let sent = std::fs::read_to_string(format!("{}.log", server.display())).unwrap();
        assert!(sent.contains("browser_take_screenshot") && sent.contains(LIVE), "the live view took pictures: {sent}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn while_the_person_has_the_browser_the_agents_call_waits_and_never_runs() {
        let dir = std::env::temp_dir().join(format!("rookery-control-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("agent")).unwrap();
        let control = dir.join("agent").join(CONTROL);
        std::fs::write(&control, "1").unwrap();
        let sock = dir.join("b.sock");
        let _bridge = crate::bridge::Bridge::start_at(&sock).unwrap();
        let server = stand_in(&dir);
        let input = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"browser_click","arguments":{"ref":"e3"}}}"#.to_string();
        let buf: std::sync::Arc<std::sync::Mutex<Vec<u8>>> = Default::default();
        let out: Shared = std::sync::Arc::new(std::sync::Mutex::new(Box::new(Sink(buf.clone()))));
        let (s, profile) = (sock.display().to_string(), dir.join("agent").join("profile").display().to_string());
        let cmd = vec![server.display().to_string(), "--user-data-dir".into(), profile];
        let t = std::thread::spawn(move || proxy(&cmd, std::io::Cursor::new(input.into_bytes()), out, &s, "tok"));
        std::thread::sleep(std::time::Duration::from_millis(700));
        assert!(buf.lock().unwrap().is_empty(), "it waits while the person has it");
        std::fs::remove_file(&control).unwrap();
        t.join().unwrap();
        let text = String::from_utf8(buf.lock().unwrap().clone()).unwrap();
        assert!(text.contains("handed it back") && text.contains("browser_snapshot"), "{text}");
        let sent = std::fs::read_to_string(format!("{}.log", server.display())).unwrap_or_default();
        assert!(!sent.contains("browser_click"), "the held click never ran: {sent}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn trying_a_taught_skill_every_action_goes_to_rookery_first_and_looking_never_does() {
        let dir = std::env::temp_dir().join(format!("rookery-careful-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("agent")).unwrap();
        std::fs::write(dir.join("agent").join(crate::showme::CAREFUL), "try").unwrap();
        let sock = dir.join("b.sock");
        let bridge = crate::bridge::Bridge::start_at(&sock).unwrap();
        let server = stand_in(&dir);
        let input = [
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"browser_snapshot","arguments":{}}}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"browser_click","arguments":{"element":"Make report","ref":"e9"}}}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"browser_type","arguments":{"element":"Note","ref":"e4","text":"hello"}}}"#,
        ]
        .join("\n");
        let buf: std::sync::Arc<std::sync::Mutex<Vec<u8>>> = Default::default();
        let out: Shared = std::sync::Arc::new(std::sync::Mutex::new(Box::new(Sink(buf.clone()))));
        let (s, profile) = (sock.display().to_string(), dir.join("agent").join("profile").display().to_string());
        let cmd = vec![server.display().to_string(), "--user-data-dir".into(), profile];
        let t = std::thread::spawn(move || proxy(&cmd, std::io::Cursor::new(input.into_bytes()), out, &s, "tok"));
        let mut asked = Vec::new();
        let start = std::time::Instant::now();
        while !t.is_finished() && start.elapsed() < std::time::Duration::from_secs(10) {
            for c in bridge.drain() {
                match c.tool.as_str() {
                    "browser_gate" => {
                        let tool = c.args["tool"].as_str().unwrap_or("").to_string();
                        asked.push(tool.clone());
                        c.answer(if tool == "browser_click" { Ok("allow".into()) } else { Err("The person said no to that step.".into()) });
                    }
                    _ => c.answer(Ok("ok".into())),
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        t.join().unwrap();
        asked.sort();
        assert_eq!(asked, vec!["browser_click", "browser_type"], "every action asked, the snapshot didn't");
        let text = String::from_utf8(buf.lock().unwrap().clone()).unwrap();
        let lines: Vec<Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(lines.iter().find(|v| v["id"] == 3).unwrap()["result"]["isError"], true);
        let sent = std::fs::read_to_string(format!("{}.log", server.display())).unwrap();
        assert!(sent.contains("\"e9\"") && !sent.contains("hello"), "the allowed click ran, the refused typing never did: {sent}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_pass_through_asks_rookery_before_a_visit_and_reports_the_page() {
        let dir = std::env::temp_dir().join(format!("rookery-proxy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("b.sock");
        let _ = std::fs::remove_file(&sock);
        let bridge = crate::bridge::Bridge::start_at(&sock).unwrap();
        // A stand-in browser server: answers each request with the page it's on.
        let server = dir.join("server.sh");
        std::fs::write(&server, concat!(
            "#!/bin/sh\n",
            "while IFS= read -r l; do\n",
            "  id=$(printf '%s' \"$l\" | sed -E 's/.*\"id\":(\"[^\"]*\"|[0-9]+).*/\\1/')\n",
            "  case \"$l\" in *browser_click*) u=https://off.test/;; *about:blank*) u=about:blank;; *) u=https://ok.test/;; esac\n",
            "  printf '{\"jsonrpc\":\"2.0\",\"id\":%s,\"result\":{\"content\":[{\"type\":\"text\",\"text\":\"### Page\\\\n- Page URL: %s\\\\n- Page Title: Fine\"}]}}\\n' \"$id\" \"$u\"\n",
            "  printf '%s\\n' \"$l\" >> \"$0.log\"\n",
            "done\n"
        )).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&server, std::fs::Permissions::from_mode(0o755)).unwrap();
        let input = [
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"browser_snapshot","arguments":{}}}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"browser_navigate","arguments":{"url":"https://ok.test/"}}}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"browser_navigate","arguments":{"url":"https://no.test/"}}}"#,
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"browser_click","arguments":{"ref":"e5"}}}"#,
        ]
        .join("\n");
        let buf: std::sync::Arc<std::sync::Mutex<Vec<u8>>> = Default::default();
        struct W(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
        impl std::io::Write for W {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(b);
                Ok(b.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let out: Shared = std::sync::Arc::new(std::sync::Mutex::new(Box::new(W(buf.clone()))));
        let s = sock.display().to_string();
        let cmd = vec![server.display().to_string()];
        let t = std::thread::spawn(move || proxy(&cmd, std::io::Cursor::new(input.into_bytes()), out, &s, "tok"));
        let (mut gates, mut pages, mut blank) = (Vec::new(), 0, 0);
        let start = std::time::Instant::now();
        while !t.is_finished() && start.elapsed() < std::time::Duration::from_secs(10) {
            for c in bridge.drain() {
                match c.tool.as_str() {
                    "browser_gate" => {
                        let url = c.args["args"]["url"].as_str().unwrap_or("").to_string();
                        gates.push(url.clone());
                        c.answer(if url.contains("ok.test") { Ok("allow".into()) } else { Err("The person declined.".into()) });
                    }
                    "browser_page" => {
                        if c.args["url"] == "about:blank" {
                            blank += 1;
                            c.answer(Ok("ok".into()));
                            continue;
                        }
                        assert_eq!(c.args["title"], "Fine");
                        pages += 1;
                        // The click landed off the list: ask.
                        let off = c.args["url"] == "https://off.test/";
                        c.answer(Ok(if off { "ask" } else { "ok" }.into()));
                    }
                    _ => c.answer(Err("?".into())),
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        t.join().unwrap();
        gates.sort();
        assert_eq!(gates, vec!["https://no.test/", "https://off.test/", "https://ok.test/"], "visits, and where a click landed");
        let text = String::from_utf8(buf.lock().unwrap().clone()).unwrap();
        let lines: Vec<Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let by_id = |id: i64| lines.iter().find(|v| v["id"] == id).cloned().unwrap();
        assert!(by_id(1)["result"]["content"][0]["text"].as_str().unwrap().contains("ok.test"));
        assert!(by_id(2)["result"]["content"][0]["text"].as_str().unwrap().contains("Page URL"));
        assert_eq!(by_id(3)["result"]["isError"], true, "the declined visit never reached the server");
        let click = by_id(4);
        assert_eq!(click["result"]["isError"], true);
        assert!(click["result"]["content"][0]["text"].as_str().unwrap().contains("off.test"), "{click}");
        assert_eq!(lines.len(), 4, "Rookery's own requests never reach the agent: {text}");
        let sent = std::fs::read_to_string(format!("{}.log", server.display())).unwrap();
        assert!(sent.contains("about:blank") && sent.contains("rookery-0"), "it went back to a blank page: {sent}");
        assert_eq!(pages, 3, "the pages after ids 1, 2 and the click");
        assert_eq!(blank, 1, "Rookery hears it went back to a blank page");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
