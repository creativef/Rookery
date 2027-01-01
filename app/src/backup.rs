// Rookery — backups of the workspace, and moving it between Macs.
//
// Once a day, before the first save, the last state.json is copied to
// <data>/backups/state-YYYY-MM-DD.json; one more copy is made before a
// migration changes the file. The newest 14 are kept. Settings > This Mac
// can back up now, restore one (after a preview, and after backing up what's
// there now), and export or import the workspace as a zip: state.json plus
// the room files, with anything that looks like a key taken out. API keys
// stay in the Keychain and never go in a backup or an export.

use std::path::{Path, PathBuf};

pub const KEEP: usize = 14;

/// Where backups live, under a data folder.
pub fn dir(data: &Path) -> PathBuf {
    data.join("backups")
}

fn stamp_now() -> (String, String) {
    let t = crate::routines::local(crate::routines::now());
    (format!("{}-{:02}-{:02}", t.year + 1900, t.mon + 1, t.mday), format!("{:02}{:02}{:02}", t.hour, t.min, t.sec))
}

/// "2026-12-23-051200": now, for a file name.
pub fn stamp() -> String {
    let (d, t) = stamp_now();
    format!("{d}-{t}")
}

/// Copy state.json to today's backup if today has none yet. Returns the file made.
pub fn daily(data: &Path) -> Option<PathBuf> {
    let state = data.join("state.json");
    if !state.is_file() {
        return None;
    }
    let (day, _) = stamp_now();
    let to = dir(data).join(format!("state-{day}.json"));
    if to.exists() {
        return None;
    }
    copy_in(&state, &to)?;
    prune(data, KEEP);
    Some(to)
}

/// A backup made now, with a reason in its name ("manual", "before-restore", "before-migration").
pub fn now(data: &Path, why: &str) -> Option<PathBuf> {
    let state = data.join("state.json");
    if !state.is_file() {
        return None;
    }
    let (day, time) = stamp_now();
    let to = dir(data).join(format!("state-{day}-{time}-{why}.json"));
    copy_in(&state, &to)?;
    prune(data, KEEP);
    Some(to)
}

fn copy_in(from: &Path, to: &Path) -> Option<()> {
    std::fs::create_dir_all(to.parent()?).ok()?;
    let tmp = to.with_extension("json.tmp");
    std::fs::copy(from, &tmp).ok()?;
    std::fs::rename(&tmp, to).ok()
}

/// Backups, newest first.
pub fn list(data: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir(data)) else { return Vec::new() };
    let mut v: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("state-") && n.to_string_lossy().ends_with(".json"))).collect();
    // names start with the date and time, so they sort by when
    v.sort();
    v.reverse();
    v
}

/// A copy made before a version change is the way back to the older
/// Rookery: it is never rotated away with the everyday ones.
pub fn kept_for_good(p: &Path) -> bool {
    p.file_name().is_some_and(|n| {
        let n = n.to_string_lossy();
        n.contains("before-format-change") || n.contains("before-older-version-saves")
    })
}

/// Keep the newest `keep` everyday backups (and every one kept for good).
pub fn prune(data: &Path, keep: usize) {
    for old in list(data).into_iter().filter(|p| !kept_for_good(p)).skip(keep) {
        let _ = std::fs::remove_file(old);
    }
}

/// What a saved workspace holds, to show before restoring it.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Preview {
    pub label: String,
    /// "23 Dec 2026, 16:09", or "24 Dec 2026" for a daily one.
    pub when: String,
    /// Why it was made, in plain words: Daily, Made by you, Before an update.
    pub why: String,
    pub agents: usize,
    pub rooms: usize,
    pub messages: usize,
    pub routines: usize,
    pub bytes: u64,
}

/// Every message in a saved workspace: each agent's own chat plus every
/// room's. The one count the app shows and its checks report, so a number on
/// screen never leaves the rooms out.
pub fn message_count(state: &serde_json::Value) -> usize {
    let msgs = |k: &str| {
        state.get(k).and_then(|x| x.as_array()).map_or(0, |list| list.iter().map(|a| a.get("messages").and_then(|m| m.as_array()).map_or(0, |m| m.len())).sum::<usize>())
    };
    // and the agents' earlier conversations
    let count = |v: &serde_json::Value, k: &str, f: &dyn Fn(&serde_json::Value) -> usize| v.get(k).and_then(|x| x.as_array()).map_or(0, |l| l.iter().map(f).sum::<usize>());
    let earlier = count(state, "agents", &|a| count(a, "convos", &|c| count(c, "messages", &|_| 1)));
    msgs("agents") + msgs("channels") + earlier
}

/// The same count for the workspace that is open now.
pub fn message_count_now(app: &crate::model::App) -> usize {
    serde_json::from_str(&crate::persist::snapshot_json(app)).map_or(0, |v| message_count(&v))
}

pub fn preview(path: &Path) -> Option<Preview> {
    let bytes = std::fs::metadata(path).ok()?.len();
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let arr = |k: &str| v.get(k).and_then(|x| x.as_array()).cloned().unwrap_or_default();
    let agents = arr("agents");
    let rooms = arr("channels");
    let name = path.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let label = label(&name);
    let (when, why) = when_why(&name);
    Some(Preview { label, when, why, agents: agents.len(), rooms: rooms.len(), messages: message_count(&v), routines: arr("routines").len(), bytes })
}

/// The reason in a backup's name, said plainly.
pub fn why_words(reason: Option<&str>) -> &'static str {
    match reason {
        None => "Daily",
        Some("manual") => "Made by you",
        Some("before-restore") => "Before a restore",
        Some(r) if r.starts_with("before-import") => "Before an import",
        Some(_) => "Before an update",
    }
}

/// "state-2026-12-20-141502-manual" -> ("20 Dec 2026, 14:15", "Made by you").
pub fn when_why(stem: &str) -> (String, String) {
    let parts: Vec<&str> = stem.trim_start_matches("state-").splitn(5, '-').collect();
    let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    if parts.len() < 3 {
        return (stem.to_string(), String::new());
    }
    let mon = parts[1].parse::<usize>().ok().and_then(|m| months.get(m.wrapping_sub(1))).copied().unwrap_or("");
    let mut when = format!("{} {mon} {}", parts[2].trim_start_matches('0'), parts[0]);
    let timed = parts.get(3).filter(|t| t.len() == 6 && t.bytes().all(|b| b.is_ascii_digit()));
    if let Some(t) = timed {
        when.push_str(&format!(", {}:{}", &t[..2], &t[2..4]));
    }
    let reason = if timed.is_some() { Some(parts.get(4).copied().unwrap_or("manual")) } else { None };
    (when, why_words(reason).to_string())
}

/// "state-2026-12-20-141502-manual" -> "20 Dec 2026, 14:15 (made by you)".
fn label(stem: &str) -> String {
    let (when, why) = when_why(stem);
    if why.is_empty() {
        return when;
    }
    format!("{when} ({})", why.to_lowercase())
}

// ------------------------------------------------------------------ secrets

/// Something that looks like an API key or token.
pub fn looks_like_key(w: &str) -> bool {
    let w = w.trim_matches(|c: char| "\"'(),;:".contains(c));
    let lower = w.to_lowercase();
    ["sk-", "sk_live", "sk_test", "ghp_", "gho_", "ghs_", "github_pat_", "xoxb-", "xoxp-", "akia", "aiza", "glpat-", "sk-or-", "sk-ant-"].iter().any(|p| lower.starts_with(p) && w.len() >= 16)
        || (w.len() >= 32 && w.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)) && w.chars().filter(|c| c.is_ascii_digit()).count() >= 4 && w.chars().filter(|c| c.is_ascii_alphabetic()).count() >= 8 && !w.contains("--"))
}

/// The JSON with every key-looking word replaced. Returns how many.
pub fn scrub(json: &str) -> (String, usize) {
    let Ok(mut v) = serde_json::from_str::<serde_json::Value>(json) else { return (json.to_string(), 0) };
    let mut n = 0;
    fn walk(v: &mut serde_json::Value, n: &mut usize) {
        match v {
            serde_json::Value::String(s) => {
                if s.split_whitespace().any(looks_like_key) {
                    let cleaned: Vec<String> = s
                        .split(' ')
                        .map(|w| if looks_like_key(w) {
                            *n += 1;
                            "[key removed]".to_string()
                        } else {
                            w.to_string()
                        })
                        .collect();
                    *s = cleaned.join(" ");
                }
            }
            serde_json::Value::Array(a) => a.iter_mut().for_each(|x| walk(x, n)),
            serde_json::Value::Object(o) => o.values_mut().for_each(|x| walk(x, n)),
            _ => {}
        }
    }
    walk(&mut v, &mut n);
    (serde_json::to_string_pretty(&v).unwrap_or_default(), n)
}

// ------------------------------------------------------------------ export and import

/// Export the workspace into `zip`: state.json (scrubbed) and the room files.
pub fn export(data: &Path, zip: &Path) -> Result<String, String> {
    let state = std::fs::read_to_string(data.join("state.json")).map_err(|_| "There's no saved workspace yet: use Rookery a moment, then export.".to_string())?;
    let (clean, removed) = scrub(&state);
    let tmp = std::env::temp_dir().join(format!("rookery-export-{}-{}", std::process::id(), crate::routines::now()));
    let inner = tmp.join("Rookery workspace");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&inner).map_err(|e| e.to_string())?;
    std::fs::write(inner.join("state.json"), clean).map_err(|e| e.to_string())?;
    let shared = data.join("shared");
    let mut files = 0;
    if shared.is_dir() {
        files = copy_tree(&shared, &inner.join("shared"));
    }
    std::fs::write(inner.join("README.txt"), "A Rookery workspace: agents, chats, rooms, routines and settings (state.json), and the files shared in rooms (shared/).\nAPI keys are not in it: they stay in the Keychain of the Mac they were added on.\nTo use it: Rookery > Settings > This Mac > Import workspace.\n").map_err(|e| e.to_string())?;
    if let Some(d) = zip.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::remove_file(zip);
    let ok = std::process::Command::new("/usr/bin/ditto").args(["-c", "-k", "--keepParent"]).arg(&inner).arg(zip).status().map(|s| s.success()).unwrap_or(false);
    let _ = std::fs::remove_dir_all(&tmp);
    if !ok {
        return Err("Couldn't make the zip".into());
    }
    Ok(format!(
        "Exported the workspace and {files} room file{}{}",
        if files == 1 { "" } else { "s" },
        if removed > 0 { format!("; {removed} key-like value{} left out", if removed == 1 { "" } else { "s" }) } else { String::new() }
    ))
}

/// Copy a folder, leaving out files that look like they hold keys.
fn copy_tree(from: &Path, to: &Path) -> usize {
    let mut n = 0;
    let Ok(rd) = std::fs::read_dir(from) else { return 0 };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if p.is_dir() {
            n += copy_tree(&p, &to.join(&name));
        } else if p.is_file() && !crate::roomfiles::is_secret_name(&name) {
            let _ = std::fs::create_dir_all(to);
            if std::fs::copy(&p, to.join(&name)).is_ok() {
                n += 1;
            }
        }
    }
    n
}

/// Unpack an exported zip to a temporary folder; returns its state.json.
pub fn unpack(zip: &Path) -> Result<PathBuf, String> {
    let tmp = std::env::temp_dir().join(format!("rookery-import-{}-{}", std::process::id(), crate::routines::now()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let ok = std::process::Command::new("/usr/bin/ditto").args(["-x", "-k"]).arg(zip).arg(&tmp).status().map(|s| s.success()).unwrap_or(false);
    if !ok {
        return Err("That file isn't a zip Rookery can open".into());
    }
    let state = tmp.join("Rookery workspace").join("state.json");
    if state.is_file() && preview(&state).is_some() {
        Ok(state)
    } else {
        Err("That zip has no Rookery workspace in it".into())
    }
}

/// Put an unpacked (or backed-up) workspace in place: what's there now is
/// backed up first. Room files come along when the export had them.
pub fn install(data: &Path, state: &Path) -> Result<(), String> {
    preview(state).ok_or("That workspace can't be read")?;
    let to = data.join("state.json");
    let tmp = to.with_extension("json.tmp");
    std::fs::create_dir_all(data).map_err(|e| e.to_string())?;
    // copied aside first: backing up what's here trims old backups, and the
    // one being restored may be the oldest
    std::fs::copy(state, &tmp).map_err(|e| e.to_string())?;
    now(data, "before-restore");
    std::fs::rename(&tmp, &to).map_err(|e| e.to_string())?;
    if let Some(shared) = state.parent().map(|p| p.join("shared")).filter(|p| p.is_dir()) {
        copy_tree(&shared, &data.join("shared"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_message_count_includes_the_rooms() {
        // 3 in agents' chats, 4 in rooms: the total is 7, never just 3
        let v = serde_json::json!({
            "agents": [{"messages": [1, 2]}, {"messages": [3]}, {}],
            "channels": [{"messages": [1, 2, 3]}, {"messages": [4]}],
        });
        assert_eq!(super::message_count(&v), 7);
        assert_eq!(super::message_count(&serde_json::json!({})), 0);
        // the open workspace counts the same way as a saved one
        let app = crate::model::App::demo();
        let by_hand: usize = app.agents.iter().map(|a| a.messages.len()).sum::<usize>() + app.channels.iter().map(|c| c.messages.len()).sum::<usize>();
        assert!(app.channels.iter().any(|c| !c.messages.is_empty()));
        assert_eq!(super::message_count_now(&app), by_hand);
    }

    #[test]
    fn an_odd_backup_name_is_labelled_without_a_crash() {
        assert!(label("state-2026-12-20-1ä234-manual").starts_with("20 Dec 2026"));
        assert_eq!(label("state-2026-12-20-141502-manual"), "20 Dec 2026, 14:15 (made by you)");
        assert_eq!(when_why("state-2026-12-23-160900-before-format-change"), ("23 Dec 2026, 16:09".to_string(), "Before an update".to_string()));
        assert_eq!(when_why("state-2026-12-20-183100-before-migration").1, "Before an update");
        assert_eq!(when_why("state-2026-12-24").1, "Daily");
    }

    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rookery-backup-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn saved(data: &Path) {
        let app = crate::model::App::demo();
        std::fs::write(data.join("state.json"), crate::persist::snapshot_json(&app)).unwrap();
    }

    #[test]
    fn a_daily_backup_is_made_once_a_day_and_only_fourteen_are_kept() {
        let data = temp("daily");
        assert_eq!(daily(&data), None, "nothing saved yet, nothing to back up");
        saved(&data);
        assert!(daily(&data).is_some());
        assert_eq!(daily(&data), None, "once a day");
        for k in 0..20 {
            std::fs::write(dir(&data).join(format!("state-2026-01-{:02}.json", k + 1)), "{}").unwrap();
        }
        prune(&data, KEEP);
        let left = list(&data);
        assert_eq!(left.len(), KEEP);
        assert!(left[0].to_string_lossy().contains(&stamp_now().0), "the newest stay");
    }

    #[test]
    fn a_restore_shows_what_it_holds_and_backs_up_what_was_there() {
        let data = temp("restore");
        saved(&data);
        let b = now(&data, "manual").unwrap();
        let p = preview(&b).unwrap();
        let demo = crate::model::App::demo();
        assert_eq!((p.agents, p.rooms), (demo.agents.len(), demo.channels.len()));
        assert!(p.messages > 0 && p.label.ends_with("(made by you)") && p.why == "Made by you", "{}", p.label);
        std::fs::write(data.join("state.json"), "{\"agents\":[]}").unwrap();
        install(&data, &b).unwrap();
        assert_eq!(preview(&data.join("state.json")).unwrap().agents, demo.agents.len());
        assert!(list(&data).iter().any(|p| p.to_string_lossy().contains("before-restore")), "what was there is kept");
    }

    #[test]
    fn restoring_the_oldest_of_fourteen_backups_works() {
        let data = temp("oldest");
        saved(&data);
        let demo = crate::persist::snapshot_json(&crate::model::App::demo());
        for k in 0..KEEP {
            std::fs::write(dir(&data).join(format!("state-2026-01-{:02}.json", k + 1)), &demo).ok().or_else(|| {
                std::fs::create_dir_all(dir(&data)).unwrap();
                std::fs::write(dir(&data).join(format!("state-2026-01-{:02}.json", k + 1)), &demo).ok()
            });
        }
        let oldest = list(&data).last().unwrap().clone();
        std::fs::write(data.join("state.json"), "{\"agents\":[]}").unwrap();
        install(&data, &oldest).unwrap();
        assert!(preview(&data.join("state.json")).unwrap().agents > 0, "it was put back");
        assert!(list(&data).iter().any(|p| p.to_string_lossy().contains("before-restore")));
    }

    #[test]
    fn an_export_never_carries_a_key_and_imports_back() {
        let data = temp("export");
        let mut app = crate::model::App::demo();
        app.agents[0].role = "Use sk-ant-api03-abcdefghijklmnopqrstuv1234 for the tests".into();
        std::fs::write(data.join("state.json"), crate::persist::snapshot_json(&app)).unwrap();
        std::fs::create_dir_all(data.join("shared/7")).unwrap();
        std::fs::write(data.join("shared/7/notes.md"), "hi").unwrap();
        std::fs::write(data.join("shared/7/.env"), "KEY=x").unwrap();
        let zip = data.join("out/Rookery workspace.zip");
        let said = export(&data, &zip).unwrap();
        assert!(said.contains("1 room file") && said.contains("1 key-like value left out"), "{said}");
        let state = unpack(&zip).unwrap();
        let text = std::fs::read_to_string(&state).unwrap();
        assert!(!text.contains("sk-ant-") && text.contains("[key removed]"));
        assert!(!state.parent().unwrap().join("shared/7/.env").exists(), "secret-looking files stay out");
        let other = temp("import");
        install(&other, &state).unwrap();
        assert!(other.join("shared/7/notes.md").exists());
        assert_eq!(preview(&other.join("state.json")).unwrap().agents, app.agents.len());
        assert!(unpack(&data.join("state.json")).is_err(), "not a zip");
    }

    #[test]
    fn keys_are_recognised_and_ordinary_words_are_not() {
        for k in ["sk-ant-api03-abcdefghijklmnop", "ghp_ABCDEFGHIJKLMNOP1234", "AKIAIOSFODNN7EXAMPLE", "sk-or-v1-0123456789abcdef0123"] {
            assert!(looks_like_key(k), "{k}");
        }
        for w in ["hello", "claude-haiku-4-5-20251001", "~/work/quill", "release-notes-2026-12-20", "Check the three call sites"] {
            assert!(!looks_like_key(w), "{w}");
        }
    }
}
