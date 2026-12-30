// Rookery — routines while the app is closed.
//
// Off until the person turns it on (Settings > Schedule). Then a small
// launchd entry (a LaunchAgent in ~/Library/LaunchAgents) starts
// `rookery --routines` once a minute. That run does nothing while the app is
// open, since the app fires its own routines. Otherwise it loads the saved
// workspace, fires each routine due in the last two minutes (a time missed
// while the Mac slept is still skipped, never made up), lets the jobs
// finish, saves, and exits. Turning it off removes the entry again.
//
// The app and a helper run never write the workspace at once: the app keeps
// a lock file while it's open, and on start it asks a running helper to save
// and stop first (jobs it was running wait for Resume, as after any quit).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub const LABEL: &str = "local.rookery.routines";
/// A routine counts as due when its time fell in the last this many seconds.
pub const WINDOW: i64 = 120;
/// The longest one helper run lasts.
pub const MAX_RUN: std::time::Duration = std::time::Duration::from_secs(3 * 3600);

pub fn launch_agents_dir() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    home.join("Library").join("LaunchAgents")
}

pub fn plist_path(dir: &Path, label: &str) -> PathBuf {
    dir.join(format!("{label}.plist"))
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The launchd entry: run `exe --routines` every minute. `env` adds
/// variables (a test's scratch HOME and PATH); nothing secret goes in it.
pub fn plist(label: &str, exe: &Path, env: &[(&str, &str)], log: &Path) -> String {
    let mut vars = String::new();
    if !env.is_empty() {
        vars.push_str("  <key>EnvironmentVariables</key>\n  <dict>\n");
        for (k, v) in env {
            vars.push_str(&format!("    <key>{}</key><string>{}</string>\n", esc(k), esc(v)));
        }
        vars.push_str("  </dict>\n");
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{}</string>
    <string>--routines</string>
  </array>
  <key>StartInterval</key><integer>60</integer>
  <key>RunAtLoad</key><false/>
  <key>ProcessType</key><string>Background</string>
  <key>LowPriorityIO</key><true/>
  <key>StandardOutPath</key><string>{}</string>
  <key>StandardErrorPath</key><string>{}</string>
{vars}</dict>
</plist>
"#,
        esc(label),
        esc(&exe.to_string_lossy()),
        esc(&log.to_string_lossy()),
        esc(&log.to_string_lossy())
    )
}

fn uid() -> u32 {
    unsafe { libc::getuid() }
}

fn launchctl(args: &[&str]) -> Result<(), String> {
    // tests never load or unload real launchd entries (the by-hand
    // scratch_launchagent check sets RR_LA to do so on purpose)
    if cfg!(test) && std::env::var("RR_LA").is_err() {
        return Ok(());
    }
    let out = std::process::Command::new("/bin/launchctl").args(args).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// Write the entry and load it.
pub fn install(dir: &Path, label: &str, exe: &Path, env: &[(&str, &str)], log: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = plist_path(dir, label);
    // a stale copy is unloaded first, or bootstrap refuses
    let _ = launchctl(&["bootout", &format!("gui/{}/{label}", uid())]);
    std::fs::write(&path, plist(label, exe, env, log)).map_err(|e| e.to_string())?;
    launchctl(&["bootstrap", &format!("gui/{}", uid()), &path.to_string_lossy()]).map_err(|e| format!("macOS didn't take the background helper: {e}"))
}

/// Unload the entry and remove its file.
pub fn uninstall(dir: &Path, label: &str) -> Result<(), String> {
    let _ = launchctl(&["bootout", &format!("gui/{}/{label}", uid())]);
    let path = plist_path(dir, label);
    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// If the entry is on but was written for another program path or log
/// (an older build, or Rookery's data folder moved), write it again as it
/// should be now and reload it. True when it was rewritten.
pub fn refresh(dir: &Path, label: &str, exe: &Path, log: &Path) -> Result<bool, String> {
    if !installed(dir, label) {
        return Ok(false);
    }
    let want = plist(label, exe, &[], log);
    if std::fs::read_to_string(plist_path(dir, label)).ok().as_deref() == Some(want.as_str()) {
        return Ok(false);
    }
    install(dir, label, exe, &[], log).map(|()| true)
}

pub fn installed(dir: &Path, label: &str) -> bool {
    plist_path(dir, label).exists()
}

// ------------------------------------------------------------------ locks

fn alive(pid: i32) -> bool {
    pid > 0 && unsafe { libc::kill(pid, 0) } == 0
}

fn read_pid(path: &Path) -> Option<i32> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// A lock file holding this process's id, removed when dropped.
pub struct Lock(PathBuf);

impl Drop for Lock {
    fn drop(&mut self) {
        if read_pid(&self.0) == Some(std::process::id() as i32) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
}

/// Take `name` in `data`, unless a live process holds it. The file is made
/// only if it isn't there (one step), so two processes can't both take it.
pub fn take(data: &Path, name: &str) -> Option<Lock> {
    use std::io::Write;
    let path = data.join(name);
    std::fs::create_dir_all(data).ok()?;
    for _ in 0..2 {
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                f.write_all(std::process::id().to_string().as_bytes()).ok()?;
                return Some(Lock(path));
            }
            Err(_) => {
                // a live holder keeps it; a dead one's (or an empty, half-made) file goes
                if read_pid(&path).is_some_and(alive) {
                    return None;
                }
                let young = std::fs::metadata(&path).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e < std::time::Duration::from_secs(2));
                if read_pid(&path).is_none() && young {
                    return None; // being written by someone right now
                }
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    None
}

/// The app's start: take the app's lock first, then ask a running helper
/// to save and stop. Err(pid) when another Rookery is already open.
pub fn claim_app(data: &Path) -> Result<Lock, Option<i32>> {
    let lock = take(data, APP_LOCK).ok_or_else(|| holder(data, APP_LOCK))?;
    stop_helper(data);
    Ok(lock)
}

/// The helper's start: its own lock, then a second look for the app (it may
/// have opened in between; it takes its lock before asking us to stop).
pub fn claim_helper(data: &Path) -> Option<Lock> {
    if holder(data, APP_LOCK).is_some() {
        return None;
    }
    let lock = take(data, HELPER_LOCK)?;
    if holder(data, APP_LOCK).is_some() {
        return None; // dropping the lock removes it
    }
    Some(lock)
}

/// Who holds `name`, if a live process does.
pub fn holder(data: &Path, name: &str) -> Option<i32> {
    read_pid(&data.join(name)).filter(|p| alive(*p))
}

pub const APP_LOCK: &str = "app.lock";
pub const HELPER_LOCK: &str = "helper.lock";

/// On the app's start: ask a running helper to save and stop, and wait for
/// it (a few seconds at most).
pub fn stop_helper(data: &Path) {
    let Some(pid) = holder(data, HELPER_LOCK) else { return };
    unsafe {
        libc::kill(pid, libc::SIGTERM);
    }
    let t = std::time::Instant::now();
    while holder(data, HELPER_LOCK).is_some() && t.elapsed() < std::time::Duration::from_secs(8) {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn on_term(_: libc::c_int) {
    STOP.store(true, Ordering::SeqCst);
}

// ------------------------------------------------------------------ the run

/// Routines due now: their time fell within the last WINDOW seconds and
/// they haven't run for it.
pub fn due(app: &crate::model::App, now: i64) -> Vec<u64> {
    app.routines
        .iter()
        .filter(|r| r.enabled && r.timed && r.on == crate::triggers::Trigger::Time)
        .filter(|r| {
            let t = r.when.next_after(now - WINDOW, r.last_at);
            t <= now && t > r.last_at
        })
        .map(|r| r.id)
        .collect()
}

fn idle(app: &crate::model::App) -> bool {
    app.runs.is_empty() && app.mail_jobs.is_empty() && app.mail_groups.is_empty() && app.room_jobs.is_empty() && app.flows.iter().all(|f| !f.running())
}

/// What's left only waits on the person (a card): nothing more will happen
/// until they answer, in the app.
fn only_waiting(app: &crate::model::App) -> bool {
    app.runs.is_empty() || app.agents.iter().any(|a| a.messages.iter().rev().take(3).any(|m| m.kind == crate::model::MsgKind::Approval))
        && app.runs.len() <= app.agents.iter().filter(|a| a.messages.iter().rev().take(3).any(|m| m.kind == crate::model::MsgKind::Approval)).count()
}

/// Fire what's due and run it to the end. Returns the names fired.
pub fn run_once(app: &mut crate::model::App, now: i64, limit: std::time::Duration, tick: std::time::Duration) -> Vec<String> {
    let ids = due(app, now);
    let names: Vec<String> = ids.iter().filter_map(|id| app.routines.iter().find(|r| r.id == *id).map(|r| r.name.clone())).collect();
    for id in &ids {
        app.run_routine(*id);
        if let Some(r) = app.routines.iter_mut().find(|r| r.id == *id) {
            r.last_at = now;
        }
    }
    if ids.is_empty() {
        return names;
    }
    let start = std::time::Instant::now();
    let mut quiet = 0;
    while start.elapsed() < limit && !STOP.load(Ordering::SeqCst) {
        app.tick_time(tick.as_secs_f32());
        quiet = if idle(app) { quiet + 1 } else { 0 };
        if quiet > 10 || (start.elapsed() > std::time::Duration::from_secs(600) && only_waiting(app)) {
            break;
        }
        std::thread::sleep(tick);
    }
    names
}

/// `rookery --routines`: started by launchd once a minute.
pub fn main() -> i32 {
    if crate::demo_only() {
        return 0;
    }
    let data = crate::persist::data_dir();
    // the app open runs its own routines
    let Some(_lock) = claim_helper(&data) else { return 0 };
    unsafe {
        libc::signal(libc::SIGTERM, on_term as *const () as libc::sighandler_t);
    }
    crate::engines::widen_path();
    let mut app = crate::model::App::new();
    app.app_name = "Rookery".into();
    crate::persist::load(&mut app);
    if !app.bg_routines {
        return 0; // turned off since the entry was made
    }
    let fired = run_once(&mut app, crate::routines::now(), MAX_RUN, std::time::Duration::from_millis(100));
    if fired.is_empty() {
        return 0;
    }
    if let Err(e) = crate::persist::save(&app) {
        eprintln!("could not save state: {e}");
        return 1;
    }
    let what = if fired.len() == 1 { format!("Routine \u{201c}{}\u{201d} ran while Rookery was closed", fired[0]) } else { format!("{} routines ran while Rookery was closed", fired.len()) };
    let _ = std::process::Command::new("/usr/bin/osascript").args(["-e", &notification_script(&what)]).status();
    0
}

/// The AppleScript for a notification: the text as one string, whatever
/// is in a routine's name.
fn notification_script(what: &str) -> String {
    format!("display notification \"{}\" with title \"Rookery\"", what.replace('\\', "\\\\").replace('"', "\\\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_routine_name_cant_break_the_notification() {
        let s = notification_script(r#"Routine "C:\tmp\" ran"#);
        assert_eq!(s, r#"display notification "Routine \"C:\\tmp\\\" ran" with title "Rookery""#);
    }
    use crate::routines::{Repeat, When};

    #[test]
    fn the_entry_runs_rookery_every_minute_and_holds_no_secret() {
        let p = plist(LABEL, Path::new("/Applications/Rookery.app/Contents/MacOS/rookery"), &[("HOME", "/tmp/x & y")], Path::new("/tmp/log"));
        assert!(p.contains("<string>local.rookery.routines</string>") && p.contains("<string>--routines</string>"));
        assert!(p.contains("<key>StartInterval</key><integer>60</integer>") && p.contains("<key>RunAtLoad</key><false/>"));
        assert!(p.contains("/tmp/x &amp; y"), "escaped");
        assert!(!crate::guard::has_secret(&p));
    }

    #[test]
    fn a_routine_is_due_only_in_its_minute_and_never_twice() {
        let mut app = crate::model::App::demo();
        app.routines.clear();
        let mut r = crate::model::Routine::blank(1, app.agents[0].id);
        r.enabled = true;
        r.timed = true;
        r.when = When { repeat: Repeat::Daily, hour: 9, minute: 0 };
        app.routines.push(r);
        let nine = crate::routines::make_local(2026, 12, 21, 9, 0);
        assert!(due(&app, nine - 30).is_empty(), "not yet");
        assert_eq!(due(&app, nine + 50), vec![1], "in its window");
        app.routines[0].last_at = nine + 50;
        assert!(due(&app, nine + 100).is_empty(), "not twice");
        app.routines[0].last_at = 0;
        assert!(due(&app, nine + 3600).is_empty(), "missed while asleep: skipped, not made up");
        app.routines[0].enabled = false;
        assert!(due(&app, nine + 50).is_empty());
    }

    #[test]
    fn a_lock_held_by_a_live_process_is_respected_and_a_stale_one_is_taken() {
        let d = std::env::temp_dir().join(format!("rookery-locks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let l = take(&d, HELPER_LOCK).expect("free");
        assert!(take(&d, HELPER_LOCK).is_none(), "held by us, alive");
        assert_eq!(holder(&d, HELPER_LOCK), Some(std::process::id() as i32));
        drop(l);
        assert_eq!(holder(&d, HELPER_LOCK), None);
        std::fs::write(d.join(APP_LOCK), "999999").unwrap(); // no such process
        assert!(holder(&d, APP_LOCK).is_none() && take(&d, APP_LOCK).is_some(), "stale lock taken");
    }

    #[test]
    fn a_second_app_is_turned_away_and_a_helper_never_runs_beside_the_app() {
        let d = std::env::temp_dir().join(format!("rookery-locks2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let first = claim_app(&d).expect("the first app");
        assert_eq!(claim_app(&d).err(), Some(Some(std::process::id() as i32)), "the second is told who has it");
        assert!(claim_helper(&d).is_none(), "the app is open");
        assert!(!d.join(HELPER_LOCK).exists(), "and the helper left no lock behind");
        drop(first);
        let h = claim_helper(&d).expect("no app: the helper runs");
        drop(h);
        // many at once: exactly one gets it
        let d2 = d.clone();
        let got: Vec<bool> = (0..8).map(|_| { let d = d2.clone(); std::thread::spawn(move || take(&d, "race.lock").map(std::mem::forget).is_some()) }).map(|t| t.join().unwrap()).collect();
        assert_eq!(got.iter().filter(|g| **g).count(), 1, "{got:?}");
    }

    #[test]
    fn a_due_routine_runs_to_the_end_with_no_window_open() {
        let dir = crate::model::engine_run::engine_tests::fake_claude_for("helper");
        let mut app = crate::model::App::demo();
        let i = crate::model::engine_run::engine_tests::claude_agent_for(&mut app, &dir);
        app.routines.clear();
        let mut r = crate::model::Routine::blank(1, app.agents[i].id);
        r.name = "Morning check".into();
        r.task = "Hello".into();
        r.enabled = true;
        r.timed = true;
        let now = crate::routines::now();
        let t = crate::routines::local(now);
        r.when = When { repeat: Repeat::Daily, hour: t.hour as u8, minute: t.min as u8 };
        app.routines.push(r);
        let fired = run_once(&mut app, now, std::time::Duration::from_secs(60), std::time::Duration::from_millis(20));
        assert_eq!(fired, vec!["Morning check".to_string()]);
        assert!(app.runs.is_empty(), "finished");
        assert!(app.agents[i].messages.iter().any(|m| m.speaker == crate::model::Speaker::Agent && m.kind == crate::model::MsgKind::Text), "answered");
        assert_eq!(app.routines[0].last_at, now);
        assert!(run_once(&mut app, now + 30, std::time::Duration::from_secs(5), std::time::Duration::from_millis(20)).is_empty(), "not twice");
    }

    /// For the by-hand check with a scratch LaunchAgent: write a scratch
    /// workspace (one Claude agent, a routine due in the next minute, the
    /// helper on) under RR_HELPER_HOME. Never the real data folder.
    #[test]
    #[ignore]
    fn write_scratch_state_for_the_launchagent_check() {
        let home = std::path::PathBuf::from(std::env::var("RR_HELPER_HOME").expect("RR_HELPER_HOME"));
        assert!(home.starts_with("/private/tmp") || home.starts_with("/tmp"), "scratch only");
        let data = home.join("Library/Application Support/openbot");
        let ws = home.join("agent");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(&ws).unwrap();
        let mut app = crate::model::App::demo();
        app.agents.truncate(1);
        let a = &mut app.agents[0];
        a.provider = crate::providers::Provider::Claude;
        a.workspace = ws.display().to_string();
        a.permission = crate::model::Permission::Workspace;
        a.queue.clear();
        a.messages.clear();
        a.session = crate::model::SessionState::Ready;
        a.queue_paused = false;
        let id = a.id;
        app.routines.clear();
        let mut r = crate::model::Routine::blank(1, id);
        r.name = "Scratch check".into();
        r.task = "Say hello".into();
        r.enabled = true;
        r.timed = true;
        let t = crate::routines::local(crate::routines::now() + 60);
        r.when = When { repeat: Repeat::Daily, hour: t.hour as u8, minute: t.min as u8 };
        app.routines.push(r);
        app.bg_routines = true;
        app.onboarded = true;
        std::fs::write(data.join("state.json"), crate::persist::snapshot_json(&app)).unwrap();
        println!("routine at {:02}:{:02}", t.hour, t.min);
    }

    #[test]
    fn a_launch_file_from_before_the_move_is_pointed_at_the_current_folder() {
        let dir = std::env::temp_dir().join(format!("rookery-la-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let label = "local.rookery.refresh-test";
        let exe = Path::new("/Applications/Rookery.app/Contents/MacOS/rookery");
        let old = Path::new("/Users/x/Library/Application Support/openbot/helper.log");
        let new = Path::new("/Users/x/Library/Application Support/Rookery/helper.log");
        assert_eq!(refresh(&dir, label, exe, new), Ok(false), "not turned on: nothing is written");
        assert!(!installed(&dir, label));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(plist_path(&dir, label), plist(label, exe, &[], old)).unwrap();
        assert_eq!(refresh(&dir, label, exe, new), Ok(true));
        let now = std::fs::read_to_string(plist_path(&dir, label)).unwrap();
        assert!(now.contains("Application Support/Rookery/helper.log") && !now.contains("openbot"), "{now}");
        assert_eq!(refresh(&dir, label, exe, new), Ok(false), "already right: left alone");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The by-hand check: add (RR_LA=add) or remove (RR_LA=remove) the
    /// scratch entry local.rookery.scratch-test, which runs RR_HELPER_EXE
    /// with HOME and PATH pointing at scratch folders.
    #[test]
    #[ignore]
    fn scratch_launchagent() {
        let label = "local.rookery.scratch-test";
        let dir = launch_agents_dir();
        match std::env::var("RR_LA").as_deref() {
            Ok("add") => {
                let home = std::env::var("RR_HELPER_HOME").unwrap();
                let path = std::env::var("RR_HELPER_PATH").unwrap();
                let exe = std::path::PathBuf::from(std::env::var("RR_HELPER_EXE").unwrap());
                let log = std::path::PathBuf::from(&home).join("helper.log");
                install(&dir, label, &exe, &[("HOME", &home), ("PATH", &path)], &log).unwrap();
                assert!(installed(&dir, label));
            }
            Ok("remove") => {
                uninstall(&dir, label).unwrap();
                assert!(!installed(&dir, label));
            }
            _ => panic!("RR_LA=add or remove"),
        }
    }
}
