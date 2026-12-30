// Rookery — signing in to each engine through the provider's own page.
//
// Rookery never handles a password or a token. It runs the CLI's own login
// command (`claude auth login`, `codex login`), which opens the provider's
// sign-in page in the browser and stores the result in the CLI's own place
// (the macOS Keychain, or ~/.codex). Rookery only reads "signed in or not".

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;

/// The real engines Rookery can drive.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum EngineKind {
    Claude,
    Codex,
}

impl EngineKind {
    pub const ALL: [EngineKind; 2] = [EngineKind::Claude, EngineKind::Codex];

    pub fn program(self) -> &'static str {
        match self {
            EngineKind::Claude => super::claude::PROGRAM,
            EngineKind::Codex => super::codex::PROGRAM,
        }
    }
    pub fn display(self) -> &'static str {
        match self {
            EngineKind::Claude => super::claude::DISPLAY,
            EngineKind::Codex => super::codex::DISPLAY,
        }
    }
    pub fn company(self) -> &'static str {
        match self {
            EngineKind::Claude => "Anthropic",
            EngineKind::Codex => "OpenAI",
        }
    }
    pub fn install_hint(self) -> &'static str {
        match self {
            EngineKind::Claude => super::claude::INSTALL,
            EngineKind::Codex => super::codex::INSTALL,
        }
    }
    pub fn status_args(self) -> &'static [&'static str] {
        match self {
            EngineKind::Claude => &["auth", "status"],
            EngineKind::Codex => &["login", "status"],
        }
    }
    pub fn login_args(self, device_code: bool) -> Vec<&'static str> {
        match (self, device_code) {
            (EngineKind::Claude, _) => vec!["auth", "login"],
            (EngineKind::Codex, false) => vec!["login"],
            (EngineKind::Codex, true) => vec!["login", "--device-auth"],
        }
    }
    pub fn logout_args(self) -> &'static [&'static str] {
        match self {
            EngineKind::Claude => &["auth", "logout"],
            EngineKind::Codex => &["logout"],
        }
    }
}

/// What Rookery knows about one engine's sign-in.
#[derive(Clone, PartialEq, Debug)]
pub enum AuthState {
    Unknown,
    Checking,
    NotInstalled,
    SignedOut,
    /// Signed in; the text says how ("claude.ai subscription", "ChatGPT").
    SignedIn(String),
    /// The check itself failed; the text says why.
    Failed(String),
}

impl AuthState {
    pub fn is_signed_in(&self) -> bool {
        matches!(self, AuthState::SignedIn(_))
    }
    /// The check has an answer (not unknown, not still checking).
    pub fn is_settled(&self) -> bool {
        !matches!(self, AuthState::Unknown | AuthState::Checking)
    }
}

/// Read `claude auth status` (JSON on stdout, exit 0 signed in, 1 not).
pub fn parse_claude_status(code: Option<i32>, out: &str) -> AuthState {
    if let Ok(v) = serde_json::from_str::<Value>(out.trim()) {
        let logged_in = v.get("loggedIn").and_then(Value::as_bool).unwrap_or(false);
        if !logged_in {
            return AuthState::SignedOut;
        }
        let how = match v.get("authMethod").and_then(Value::as_str).unwrap_or("") {
            "claude.ai" => "claude.ai account",
            "api_key" | "api_key_helper" => "Console API key",
            "oauth_token" => "long-lived token",
            "third_party" => "cloud provider",
            _ => "signed in",
        };
        let who = ["email", "emailAddress", "account"]
            .iter()
            .find_map(|k| v.get(*k).and_then(Value::as_str))
            .map(|e| format!("{how} \u{00b7} {e}"))
            .unwrap_or_else(|| how.to_string());
        return AuthState::SignedIn(who);
    }
    match code {
        Some(0) => AuthState::SignedIn("signed in".into()),
        Some(1) => AuthState::SignedOut,
        _ => AuthState::Failed("Couldn't read Claude Code's sign-in status.".into()),
    }
}

/// Read `codex login status` ("Logged in using ChatGPT" / "Not logged in").
pub fn parse_codex_status(code: Option<i32>, text: &str) -> AuthState {
    let t = text.to_lowercase();
    if t.contains("not logged in") {
        return AuthState::SignedOut;
    }
    // Newer versions word it differently and may not exit 0; trust the words.
    if code == Some(0) || t.contains("logged in") {
        if t.contains("chatgpt") {
            return AuthState::SignedIn("ChatGPT account".into());
        }
        if t.contains("api key") || t.contains("apikey") {
            return AuthState::SignedIn("OpenAI API key".into());
        }
        return AuthState::SignedIn("signed in".into());
    }
    // Say what Codex printed, so a surprise can be read off the card.
    let said = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(|l| crate::truncate(l, 120))
        .unwrap_or_else(|| format!("no output, exit code {code:?}"));
    AuthState::Failed(format!("Couldn't read Codex's sign-in status. It said: {said}"))
}

/// Run a short CLI command and wait for it, with a time limit. Meant for a
/// background thread. Returns (exit code, stdout, stderr), or `None` when the
/// program isn't installed.
pub fn run_quick(
    program: &str,
    args: &[&str],
    limit: Duration,
) -> Option<(Option<i32>, String, String)> {
    let mut child = match Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => return Some((None, String::new(), e.to_string())),
    };
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < limit => std::thread::sleep(Duration::from_millis(30)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Some((None, String::new(), "timed out".into()));
            }
        }
    }
    match child.wait_with_output() {
        Ok(o) => Some((
            o.status.code(),
            String::from_utf8_lossy(&o.stdout).into_owned(),
            String::from_utf8_lossy(&o.stderr).into_owned(),
        )),
        Err(e) => Some((None, String::new(), e.to_string())),
    }
}

/// Check one engine's sign-in. Blocking: call it on a background thread.
pub fn check(kind: EngineKind) -> AuthState {
    match run_quick(kind.program(), kind.status_args(), Duration::from_secs(20)) {
        None => AuthState::NotInstalled,
        Some((code, out, err)) => match kind {
            EngineKind::Claude => parse_claude_status(code, &out),
            EngineKind::Codex => parse_codex_status(code, &format!("{out}\n{err}")),
        },
    }
}

/// A status check running in the background.
pub struct Check {
    pub kind: EngineKind,
    rx: Receiver<AuthState>,
}

impl Check {
    pub fn start(kind: EngineKind) -> Check {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(check(kind));
        });
        Check { kind, rx }
    }
    /// The answer, once it has arrived.
    pub fn poll(&self) -> Option<AuthState> {
        match self.rx.try_recv() {
            Ok(s) => Some(s),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                Some(AuthState::Failed("The status check stopped.".into()))
            }
        }
    }
}

impl Check {
    /// Sign out, then check again, on a background thread.
    pub fn sign_out_then_check(kind: EngineKind) -> Check {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let state = match sign_out(kind) {
                Ok(()) => check(kind),
                Err(why) => AuthState::Failed(why),
            };
            let _ = tx.send(state);
        });
        Check { kind, rx }
    }
}

/// What a running sign-in has told us so far.
#[derive(Clone, PartialEq, Debug)]
pub enum LoginEvent {
    /// The provider's sign-in page, to open again if the browser didn't.
    Url(String),
    /// A one-time code to type on the provider's page (Codex device sign-in).
    Code(String),
    /// The login command ended; `true` when it exited successfully.
    Finished(bool),
}

/// Find the first web address in a line of CLI output.
pub fn find_url(line: &str) -> Option<String> {
    let start = line.find("https://")?;
    let url: String = line[start..]
        .chars()
        .take_while(|c| !c.is_whitespace() && *c != '"' && *c != '\'' && *c != ')')
        .collect();
    (url.len() > "https://".len()).then_some(url)
}

/// A device code looks like "ABCD-1234": letters and digits around a dash.
pub fn find_device_code(line: &str) -> Option<String> {
    line.split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-'))
        .find(|w| {
            let parts: Vec<&str> = w.split('-').collect();
            parts.len() == 2
                && parts.iter().all(|p| {
                    (4..=6).contains(&p.len()) && p.chars().all(|c| c.is_ascii_alphanumeric())
                })
                && w.chars().any(|c| c.is_ascii_digit())
                && w.chars()
                    .filter(|c| c.is_ascii_alphabetic())
                    .all(|c| c.is_ascii_uppercase())
        })
        .map(str::to_string)
}

/// A sign-in in progress: the CLI's login command, which opened the
/// provider's page in the browser and waits for it to finish.
pub struct Login {
    pub kind: EngineKind,
    rx: Receiver<LoginEvent>,
    child: Arc<Mutex<Option<Child>>>,
    stdin: Option<ChildStdin>,
    pub url: Option<String>,
    pub code: Option<String>,
    pub finished: Option<bool>,
}

impl Login {
    /// Start the login command. `Err` carries a plain sentence.
    pub fn start(kind: EngineKind, device_code: bool) -> Result<Login, String> {
        Self::start_with(kind, kind.program(), &kind.login_args(device_code))
    }

    pub fn start_with(kind: EngineKind, program: &str, args: &[&str]) -> Result<Login, String> {
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::NotFound {
                    format!(
                        "{} isn't installed. Install it with: {}",
                        kind.display(),
                        kind.install_hint()
                    )
                } else {
                    format!("Couldn't start {} sign-in: {e}", kind.display())
                }
            })?;
        let (tx, rx) = mpsc::channel();
        let stdin = child.stdin.take();
        // Read both streams: the CLIs print the link on either. Lines are
        // only scanned for a link or code, never stored or logged.
        let mut readers = Vec::new();
        if let Some(out) = child.stdout.take() {
            readers.push(spawn_scan(Box::new(out), tx.clone()));
        }
        if let Some(err) = child.stderr.take() {
            readers.push(spawn_scan(Box::new(err), tx.clone()));
        }
        let slot = Arc::new(Mutex::new(Some(child)));
        let wait_slot = slot.clone();
        std::thread::spawn(move || {
            for r in readers {
                let _ = r.join();
            }
            let ok = wait_slot
                .lock()
                .ok()
                .and_then(|mut g| g.as_mut().and_then(|c| c.wait().ok()))
                .map(|s| s.success())
                .unwrap_or(false);
            let _ = tx.send(LoginEvent::Finished(ok));
        });
        Ok(Login {
            kind,
            rx,
            child: slot,
            stdin,
            url: None,
            code: None,
            finished: None,
        })
    }

    /// Take in what the CLI has printed. Call every frame.
    pub fn poll(&mut self) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                LoginEvent::Url(u) => {
                    if self.url.is_none() {
                        self.url = Some(u);
                    }
                }
                LoginEvent::Code(c) => self.code = Some(c),
                LoginEvent::Finished(ok) => self.finished = Some(ok),
            }
        }
    }

    /// Send the code the provider's page showed, for CLIs that ask for it
    /// ("Paste code here if prompted"). The code is passed straight through.
    pub fn send_code(&mut self, code: &str) {
        if let Some(stdin) = self.stdin.as_mut() {
            let _ = writeln!(stdin, "{}", code.trim());
            let _ = stdin.flush();
        }
    }

    pub fn cancel(&mut self) {
        if let Ok(mut g) = self.child.lock() {
            if let Some(c) = g.as_mut() {
                let _ = c.kill();
            }
        }
    }
}

fn spawn_scan(
    stream: Box<dyn std::io::Read + Send>,
    tx: mpsc::Sender<LoginEvent>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        for line in BufReader::new(stream).lines().map_while(Result::ok) {
            if let Some(u) = find_url(&line) {
                // The local callback address isn't a page to show the person.
                if !u.starts_with("https://localhost") && !u.starts_with("https://127.0.0.1") {
                    let _ = tx.send(LoginEvent::Url(u));
                }
            } else if let Some(c) = find_device_code(&line) {
                let _ = tx.send(LoginEvent::Code(c));
            }
        }
    })
}

/// Sign out. Blocking: call it on a background thread.
pub fn sign_out(kind: EngineKind) -> Result<(), String> {
    match run_quick(kind.program(), kind.logout_args(), Duration::from_secs(20)) {
        None => Err(format!("{} isn't installed.", kind.display())),
        Some((Some(0), _, _)) => Ok(()),
        Some((_, out, err)) => {
            let t = format!("{out} {err}").to_lowercase();
            if t.contains("not logged in") {
                Ok(())
            } else {
                Err(format!("{} couldn't sign out.", kind.display()))
            }
        }
    }
}

/// Open a web page in the default browser.
pub fn open_in_browser(url: &str) {
    if !url.starts_with("https://") {
        return;
    }
    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg(url).spawn();
    #[cfg(not(target_os = "macos"))]
    let _ = Command::new("xdg-open").arg(url).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_status_json_reads_as_three_states() {
        let out = r#"{"loggedIn": false, "authMethod": "none", "apiProvider": "firstParty"}"#;
        assert_eq!(parse_claude_status(Some(1), out), AuthState::SignedOut);
        let inn = r#"{"loggedIn": true, "authMethod": "claude.ai", "email": "d@example.com"}"#;
        assert_eq!(
            parse_claude_status(Some(0), inn),
            AuthState::SignedIn("claude.ai account \u{00b7} d@example.com".into())
        );
        assert!(matches!(
            parse_claude_status(Some(2), "garbage"),
            AuthState::Failed(_)
        ));
        assert_eq!(
            parse_claude_status(Some(1), "garbage"),
            AuthState::SignedOut
        );
    }

    #[test]
    fn codex_status_text_reads_as_three_states() {
        assert_eq!(
            parse_codex_status(Some(1), "Not logged in\n"),
            AuthState::SignedOut
        );
        assert_eq!(
            parse_codex_status(Some(0), "Logged in using ChatGPT\n"),
            AuthState::SignedIn("ChatGPT account".into())
        );
        assert_eq!(
            parse_codex_status(Some(0), "Logged in using an API key - sk-***abc\n"),
            AuthState::SignedIn("OpenAI API key".into())
        );
        assert!(matches!(
            parse_codex_status(Some(3), "boom"),
            AuthState::Failed(_)
        ));
    }

    #[test]
    fn a_missing_cli_is_not_installed() {
        assert!(run_quick("rookery-no-such-cli", &[], Duration::from_secs(1)).is_none());
    }

    #[test]
    fn links_and_device_codes_are_found_in_cli_output() {
        assert_eq!(
            find_url("https://claude.ai/oauth/authorize?x=1&y=2"),
            Some("https://claude.ai/oauth/authorize?x=1&y=2".into())
        );
        assert_eq!(
            find_url("navigate to this URL: https://auth.openai.com/oauth/authorize?a=b then"),
            Some("https://auth.openai.com/oauth/authorize?a=b".into())
        );
        assert_eq!(
            find_url("Starting local login server on http://localhost:1455."),
            None
        );
        assert_eq!(
            find_device_code("Enter this one-time code: ABCD-12EF"),
            Some("ABCD-12EF".into())
        );
        assert_eq!(find_device_code("Opening browser to sign in-now"), None);
        assert_eq!(find_device_code("claude-sonnet-5"), None);
    }

    /// A fake login command: prints the link like Claude Code does, waits
    /// for a pasted code, and succeeds only if it gets "good-code".
    fn fake_login(kind: EngineKind) -> Login {
        let script = "echo 'Opening browser to sign in…'; echo \"If the browser didn't open, visit:\"; \
                      echo 'https://claude.ai/oauth/authorize?abc=1'; printf 'Paste code here if prompted > '; \
                      read c; [ \"$c\" = good-code ]";
        Login::start_with(kind, "sh", &["-c", script]).unwrap()
    }

    fn wait(l: &mut Login) {
        let t = std::time::Instant::now();
        while l.finished.is_none() && t.elapsed() < Duration::from_secs(5) {
            l.poll();
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_sign_in_shows_the_providers_page_and_succeeds_with_the_code() {
        let mut l = fake_login(EngineKind::Claude);
        let t = std::time::Instant::now();
        while l.url.is_none() && t.elapsed() < Duration::from_secs(5) {
            l.poll();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            l.url.as_deref(),
            Some("https://claude.ai/oauth/authorize?abc=1")
        );
        l.send_code("good-code");
        wait(&mut l);
        assert_eq!(l.finished, Some(true));
    }

    #[test]
    fn a_cancelled_sign_in_ends_as_not_signed_in() {
        let mut l = fake_login(EngineKind::Codex);
        l.cancel();
        wait(&mut l);
        assert_eq!(l.finished, Some(false));
    }

    #[test]
    fn a_missing_cli_cannot_start_a_sign_in() {
        let err = Login::start_with(EngineKind::Codex, "rookery-no-such-cli", &[])
            .err()
            .unwrap();
        assert!(err.contains("isn't installed") && err.contains("npm"));
    }
}
