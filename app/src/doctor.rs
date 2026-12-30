//! Rookery doctor: one look at everything a run needs on this Mac (the
//! engines and their sign-ins, saved keys and whether the Keychain hands
//! them over, how the app is signed, the tool bridge, Node for the browser,
//! disk space and the data folder). Each problem is one plain line with the
//! fix. Shown in Settings > This Mac, and printed by `rookery doctor`.
//!
//! Gathering touches the system (and, for keys, asks the Keychain, which
//! may show macOS's own prompt); judging is plain code over the facts, so
//! it's tested without either.

use crate::engines::auth::{AuthState, EngineKind};
use crate::engines::keys::KeyProvider;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Ok,
    Note,
    Warn,
    Fail,
}

/// What a problem's button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fix {
    None,
    /// Settings > Providers: sign in, or paste a key again.
    Providers,
    /// Re-read the saved keys, so macOS asks and Always Allow can be chosen.
    AskKeychain,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub area: &'static str,
    pub level: Level,
    pub line: String,
    /// What to do, in words (empty when fine).
    pub step: String,
    pub fix: Fix,
}

/// How the app on disk is signed.
#[derive(Clone, Debug, PartialEq)]
pub enum Signing {
    /// Not inside an .app (a build folder or `cargo run`).
    NotBundled,
    AdHoc,
    /// Signed by this certificate.
    By(String),
    Unknown(String),
}

/// Everything the doctor looks at, gathered once.
#[derive(Clone, Debug)]
pub struct Facts {
    pub engines: Vec<(EngineKind, Option<std::path::PathBuf>, AuthState)>,
    /// Keys Rookery saved, and what the Keychain said when asked.
    pub keys: Vec<(KeyProvider, Result<bool, String>)>,
    pub signing: Signing,
    pub bridge_error: Option<String>,
    pub npx: Option<std::path::PathBuf>,
    pub free_bytes: Option<u64>,
    pub data_dir: std::path::PathBuf,
    pub data_ok: Result<(), String>,
    /// The old shared folder, when Rookery's workspace was copied out of it.
    pub moved_from: Option<std::path::PathBuf>,
    /// Agents that use each engine or key, so an unused one isn't a problem.
    pub uses: Vec<String>,
}

const NOT_YET: &str = "doesn't exist yet";

const LOW_DISK: u64 = 2 * 1024 * 1024 * 1024;

pub fn judge(f: &Facts) -> Vec<Check> {
    let mut out = Vec::new();
    let used = |name: &str| f.uses.iter().any(|u| u == name);
    for (kind, path, state) in &f.engines {
        let name = kind.display();
        let needed = used(name);
        let (level, line, step, fix) = match (path, state) {
            (None, _) => (
                if needed { Level::Fail } else { Level::Note },
                format!("{name} isn't installed{}.", if needed { ", and an agent uses it" } else { "" }),
                format!("Install {name}, then quit and reopen Rookery."),
                Fix::None,
            ),
            (Some(_), AuthState::SignedIn(how)) => (Level::Ok, format!("{name} is signed in ({how})."), String::new(), Fix::None),
            (Some(_), AuthState::SignedOut) => (
                if needed { Level::Fail } else { Level::Note },
                format!("{name} is signed out."),
                "Open Settings > Providers and press Sign in.".into(),
                Fix::Providers,
            ),
            (Some(_), AuthState::Failed(e)) => (Level::Warn, format!("Rookery couldn't tell whether {name} is signed in: {e}"), "Open Settings > Providers and check it again.".into(), Fix::Providers),
            (Some(_), _) => (Level::Note, format!("{name} is installed; its sign-in hasn't been checked yet."), String::new(), Fix::None),
        };
        out.push(Check { area: "Engines", level, line, step, fix });
    }
    for (kp, read) in &f.keys {
        let name = kp.display();
        out.push(match read {
            Ok(true) => Check { area: "Keys", level: Level::Ok, line: format!("The {name} key is saved, and macOS hands it to Rookery."), step: String::new(), fix: Fix::None },
            Ok(false) => Check {
                area: "Keys",
                level: if used(name) { Level::Fail } else { Level::Warn },
                line: format!("Rookery remembers a {name} key, but the Keychain has none."),
                step: "Paste the key again in Settings > Providers > API keys.".into(),
                fix: Fix::Providers,
            },
            Err(e) => Check {
                area: "Keys",
                level: Level::Fail,
                line: format!("macOS won't hand the saved {name} key to Rookery ({e})."),
                step: "Press Ask again and choose Always Allow (type your Mac login password), or paste the key again in Settings > Providers > API keys.".into(),
                fix: Fix::AskKeychain,
            },
        });
    }
    out.push(match &f.signing {
        Signing::By(who) => Check { area: "This app", level: Level::Ok, line: format!("Signed as \u{201c}{who}\u{201d}: macOS keeps trusting it after a rebuild."), step: String::new(), fix: Fix::None },
        Signing::AdHoc => Check {
            area: "This app",
            level: Level::Warn,
            line: "Signed ad-hoc: after every rebuild macOS asks again before it hands over saved keys.".into(),
            step: "Make a \u{201c}Rookery Local\u{201d} code-signing certificate once in Keychain Access (docs/signing.md), then rebuild.".into(),
            fix: Fix::None,
        },
        Signing::NotBundled => Check { area: "This app", level: Level::Note, line: "Running from a build folder, not Rookery.app.".into(), step: String::new(), fix: Fix::None },
        Signing::Unknown(e) => Check { area: "This app", level: Level::Note, line: format!("Couldn't read how this app is signed: {e}"), step: String::new(), fix: Fix::None },
    });
    out.push(match &f.bridge_error {
        None => Check { area: "Tools", level: Level::Ok, line: "Agents' tools (messages, memory, the board) have had no trouble starting.".into(), step: String::new(), fix: Fix::None },
        Some(e) => Check {
            area: "Tools",
            level: Level::Fail,
            line: format!("Agents can't reach Rookery's tools: {e}"),
            step: "Quit and reopen Rookery. If it stays, restart the Mac (a stale socket in the temporary folder).".into(),
            fix: Fix::None,
        },
    });
    out.push(match &f.npx {
        Some(_) => Check { area: "Browser", level: Level::Ok, line: "Node.js is installed, so agents can have a browser.".into(), step: String::new(), fix: Fix::None },
        None => Check {
            area: "Browser",
            level: if used("browser") { Level::Warn } else { Level::Note },
            line: "Node.js isn't installed, so no agent can open a browser.".into(),
            step: "Install Node.js from nodejs.org, then quit and reopen Rookery.".into(),
            fix: Fix::None,
        },
    });
    out.push(match f.free_bytes {
        Some(b) if b < LOW_DISK => Check {
            area: "Disk",
            level: Level::Warn,
            line: format!("Only {} free on this disk: safety copies and big runs may fail.", gb(b)),
            step: "Free some space, or lower how many safety copies are kept (Settings > This Mac).".into(),
            fix: Fix::None,
        },
        Some(b) => Check { area: "Disk", level: Level::Ok, line: format!("{} free.", gb(b)), step: String::new(), fix: Fix::None },
        None => Check { area: "Disk", level: Level::Note, line: "Couldn't read the free space.".into(), step: String::new(), fix: Fix::None },
    });
    out.push(match &f.data_ok {
        Ok(()) => Check {
            area: "Your data",
            level: Level::Ok,
            line: match &f.moved_from {
                // the start-up note about the move, readable again here
                Some(old) => format!(
                    "Rookery's folder is there and can be written ({}). Its workspace was copied here from {}; the originals are still there, with state.json renamed to {}.",
                    tilde(&f.data_dir),
                    tilde(old),
                    crate::moving::LEFT_BEHIND
                ),
                None => format!("Rookery's folder is there and can be written ({}).", tilde(&f.data_dir)),
            },
            step: String::new(),
            fix: Fix::None,
        },
        Err(e) if e.starts_with(NOT_YET) => Check { area: "Your data", level: Level::Note, line: format!("Rookery's folder {e}."), step: String::new(), fix: Fix::None },
        Err(e) => Check { area: "Your data", level: Level::Fail, line: format!("Rookery's folder has a problem: {e}"), step: format!("Check {} in Finder (Get Info > Sharing & Permissions).", tilde(&f.data_dir)), fix: Fix::None },
    });
    out
}

fn gb(b: u64) -> String {
    format!("{:.1} GB", b as f64 / 1e9)
}

fn tilde(p: &std::path::Path) -> String {
    let full = p.display().to_string();
    match std::env::var("HOME") {
        Ok(h) if !h.is_empty() && full.starts_with(&h) => format!("~{}", &full[h.len()..]),
        _ => full,
    }
}

/// The worst level, for a one-word summary.
pub fn worst(checks: &[Check]) -> Level {
    checks.iter().map(|c| c.level).max().unwrap_or(Level::Ok)
}

/// How the running app is signed, from `codesign -dvv`.
pub fn signing_of(exe: &std::path::Path) -> Signing {
    let Some(bundle) = exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")) else { return Signing::NotBundled };
    match std::process::Command::new("/usr/bin/codesign").arg("-dvv").arg(bundle).output() {
        Ok(o) => read_signing(&String::from_utf8_lossy(&o.stderr)),
        Err(e) => Signing::Unknown(e.to_string()),
    }
}

pub fn read_signing(text: &str) -> Signing {
    if let Some(who) = text.lines().find_map(|l| l.strip_prefix("Authority=")) {
        return Signing::By(who.trim().to_string());
    }
    if text.lines().any(|l| l.trim() == "Signature=adhoc" || l.contains("flags=0x2(adhoc)")) {
        return Signing::AdHoc;
    }
    Signing::Unknown(text.lines().next().unwrap_or("no answer").to_string())
}

pub fn free_bytes(dir: &std::path::Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let mut at = dir.to_path_buf();
    while !at.exists() {
        at = at.parent()?.to_path_buf();
    }
    let c = std::ffi::CString::new(at.as_os_str().as_bytes()).ok()?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return None;
    }
    Some(s.f_bavail as u64 * s.f_frsize as u64)
}

/// Whether the folder is usable, without writing anything into it.
fn data_ok(dir: &std::path::Path) -> Result<(), String> {
    if !dir.exists() {
        return Err(format!("{NOT_YET} (it's made with the first save)"));
    }
    let m = std::fs::metadata(dir).map_err(|e| e.to_string())?;
    if !m.is_dir() {
        return Err("it's a file, not a folder".into());
    }
    if m.permissions().readonly() {
        return Err("it's read-only".into());
    }
    let state = dir.join("state.json");
    if state.exists() {
        std::fs::File::open(&state).map_err(|e| format!("state.json can't be read: {e}"))?;
    }
    Ok(())
}

impl crate::model::App {
    /// Look at everything. `ask_keys`: read each saved key from the
    /// Keychain (macOS may ask the person); off, keys are left unchecked.
    pub fn gather_facts(&self, ask_keys: bool) -> Facts {
        let engines = EngineKind::ALL
            .iter()
            .map(|k| {
                let path = which(k.program());
                let state = self.auth.get(k).cloned().unwrap_or(AuthState::Unknown);
                (*k, path, state)
            })
            .collect();
        let keys = if ask_keys {
            self.keys_saved.iter().map(|k| (*k, crate::engines::keys::load_checked(*k).map(|v| v.is_some()))).collect()
        } else {
            Vec::new()
        };
        let mut uses: Vec<String> = Vec::new();
        for a in self.agents.iter().filter(|a| !a.archived) {
            let p = a.on_backup.as_ref().map(|h| h.provider).unwrap_or(a.provider);
            let engine = match p {
                crate::providers::Provider::Codex => "Codex",
                p if p.is_real() => "Claude Code",
                _ => continue,
            };
            uses.push(engine.into());
            if let Some(k) = p.key_provider() {
                uses.push(k.display().into());
            }
            if a.web {
                uses.push("browser".into());
            }
        }
        let dir = crate::persist::data_dir();
        Facts {
            engines,
            keys,
            signing: std::env::current_exe().map(|e| signing_of(&e)).unwrap_or(Signing::NotBundled),
            bridge_error: self.bridge_error.clone(),
            npx: crate::engines::browser::npx(),
            free_bytes: free_bytes(&dir),
            data_ok: data_ok(&dir),
            moved_from: {
                let home = std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default());
                let old = crate::moving::old_dir_in(&home);
                (old != dir && old.join(crate::moving::LEFT_BEHIND).exists()).then_some(old)
            },
            data_dir: dir,
            uses,
        }
    }
}

fn which(name: &str) -> Option<std::path::PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join(name)).find(|p| p.is_file())
}

/// `rookery doctor`: the same checks in Terminal. Reads the saved state,
/// changes nothing. Exits 1 when something fails.
pub fn cli() -> i32 {
    crate::engines::widen_path();
    let mut app = crate::model::App::demo();
    crate::persist::load_read_only(&mut app);
    for k in EngineKind::ALL {
        app.auth.insert(k, crate::engines::auth::check(k));
    }
    let checks = judge(&app.gather_facts(true));
    for c in &checks {
        let mark = match c.level {
            Level::Ok => "ok  ",
            Level::Note => "note",
            Level::Warn => "warn",
            Level::Fail => "FAIL",
        };
        println!("{mark}  {:<10} {}", c.area, c.line);
        if !c.step.is_empty() && c.level >= Level::Warn {
            println!("      {:<10} \u{2192} {}", "", c.step);
        }
    }
    let w = worst(&checks);
    println!();
    println!("{}", summary(w, false));
    i32::from(w == Level::Fail)
}

pub fn summary(w: Level, below: bool) -> String {
    let at = if below { "below" } else { "above" };
    match w {
        Level::Ok | Level::Note => "Everything Rookery needs is in place.".into(),
        Level::Warn => format!("Rookery works, with the warnings {at}."),
        Level::Fail => format!("Something {at} stops agents from running. Each line says how to fix it."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        Facts {
            engines: vec![
                (EngineKind::Claude, Some("/usr/local/bin/claude".into()), AuthState::SignedIn("claude.ai account".into())),
                (EngineKind::Codex, None, AuthState::NotInstalled),
            ],
            keys: vec![(KeyProvider::OpenRouter, Ok(true))],
            signing: Signing::By("Rookery Local".into()),
            bridge_error: None,
            npx: Some("/opt/homebrew/bin/npx".into()),
            free_bytes: Some(50_000_000_000),
            data_dir: "/tmp/x".into(),
            data_ok: Ok(()),
            moved_from: None,
            uses: vec!["Claude Code".into(), "OpenRouter".into()],
        }
    }

    #[test]
    fn the_data_folder_move_can_be_read_again_on_this_mac() {
        let mut f = facts();
        f.data_dir = "/Users/d/Library/Application Support/Rookery".into();
        f.moved_from = Some("/Users/d/Library/Application Support/openbot".into());
        let c = judge(&f);
        let line = &c.iter().find(|x| x.area == "Your data").unwrap().line;
        assert!(line.contains("copied here from") && line.contains("openbot") && line.contains(crate::moving::LEFT_BEHIND), "{line}");
    }

    #[test]
    fn a_healthy_mac_is_all_ok_and_an_unused_missing_engine_is_only_a_note() {
        let c = judge(&facts());
        assert_eq!(worst(&c), Level::Note);
        assert!(c.iter().any(|x| x.line == "Codex isn't installed." && x.level == Level::Note));
    }

    #[test]
    fn a_keychain_refusal_is_a_failure_with_the_fix_to_press() {
        let mut f = facts();
        f.keys = vec![(KeyProvider::OpenRouter, Err("The user name or passphrase you entered is not correct.".into()))];
        f.signing = Signing::AdHoc;
        let c = judge(&f);
        let key = c.iter().find(|x| x.area == "Keys").unwrap();
        assert_eq!(key.level, Level::Fail);
        assert_eq!(key.fix, Fix::AskKeychain);
        assert!(key.step.contains("Always Allow"));
        let sign = c.iter().find(|x| x.area == "This app").unwrap();
        assert!(sign.level == Level::Warn && sign.step.contains("Rookery Local"));
        assert_eq!(worst(&c), Level::Fail);
    }

    #[test]
    fn a_signed_out_engine_an_agent_uses_fails_and_points_at_sign_in() {
        let mut f = facts();
        f.engines[0].2 = AuthState::SignedOut;
        f.bridge_error = Some("couldn't open the tool bridge".into());
        f.free_bytes = Some(1_000_000_000);
        let c = judge(&f);
        let e = c.iter().find(|x| x.line == "Claude Code is signed out.").unwrap();
        assert!(e.level == Level::Fail && e.fix == Fix::Providers);
        assert!(c.iter().any(|x| x.area == "Tools" && x.level == Level::Fail));
        assert!(c.iter().any(|x| x.area == "Disk" && x.level == Level::Warn));
    }

    #[test]
    fn codesign_output_reads_as_how_the_app_is_signed() {
        assert_eq!(read_signing("Executable=/A/Rookery.app/Contents/MacOS/rookery\nIdentifier=local.rookery.app\nAuthority=Rookery Local\nSigned Time=..."), Signing::By("Rookery Local".into()));
        assert_eq!(read_signing("Executable=/A\nCodeDirectory v=20400 size=1 flags=0x2(adhoc) hashes=1\nSignature=adhoc\n"), Signing::AdHoc);
        assert!(matches!(signing_of(std::path::Path::new("/tmp/target/release/rookery")), Signing::NotBundled));
    }
}
