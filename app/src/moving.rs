// Rookery — its own data folder.
//
// Rookery began life saving into `~/Library/Application Support/openbot`,
// which is also the folder of a different app (OpenBot). Removing that app
// with a cleaner would have taken Rookery's workspace and backups with it.
// So Rookery now keeps its things in `~/Library/Application Support/Rookery`.
//
// On the first start of a build that knows this, Rookery's own files are
// COPIED across (never moved): state.json and its older copies, backups,
// undo copies, room files, tables and the agents' browser profiles. The copy
// is checked (the workspace reads, and every file is there at the same
// size) before a marker file switches Rookery over. OpenBot's own files are
// never touched. In the old folder only state.json is renamed (to
// state.moved-to-Rookery.json), so an older Rookery opened later starts
// empty instead of quietly carrying on with yesterday's workspace. Rename it
// back to state.json to undo that.
//
// If anything goes wrong (not enough space, a file that won't copy, a
// workspace that doesn't read), Rookery keeps using the old folder and says so.

use std::path::{Path, PathBuf};

/// The file in the new folder that says the move is done.
pub const MARKER: &str = ".rookery-home";
/// What the old state.json is renamed to once the copy is checked.
pub const LEFT_BEHIND: &str = "state.moved-to-Rookery.json";
/// Rookery's own things in the old folder. Everything else there is OpenBot's.
pub const OURS: &[&str] = &["state.json", "backups", "snapshots", "shared", "tables", "browser", "helper.log"];

fn home() -> PathBuf {
    std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."))
}

pub fn old_dir_in(home: &Path) -> PathBuf {
    home.join("Library").join("Application Support").join("openbot")
}

pub fn new_dir_in(home: &Path) -> PathBuf {
    home.join("Library").join("Application Support").join("Rookery")
}

/// Rookery's folder under `home`: the new one once the move is done.
pub fn data_dir_in(home: &Path) -> PathBuf {
    let new = new_dir_in(home);
    if new.join(MARKER).is_file() {
        new
    } else {
        old_dir_in(home)
    }
}

/// Whether this program may use the person's real folders and Keychain: only
/// the app itself (inside Rookery.app), or any build given a scratch home
/// (HOME set to somewhere other than the account's own home). Test and
/// development builds run on the real home are refused.
pub fn real_data_allowed_for(exe: &Path, home: &Path, account_home: &Path) -> bool {
    let in_app = exe.to_string_lossy().contains(".app/Contents/MacOS/");
    let trim = |p: &Path| p.to_string_lossy().trim_end_matches('/').to_string();
    in_app || trim(home) != trim(account_home)
}

/// Said when a test or development build is started on the real home.
pub const REFUSED: &str = "This is a test build of Rookery. It doesn't open your own workspace or Keychain. Use --try or --screenshot for sample agents, or set HOME to a scratch folder.";

/// The account's own home folder, from the system (not from HOME).
fn account_home() -> Option<PathBuf> {
    #[cfg(unix)]
    unsafe {
        let mut pw: libc::passwd = std::mem::zeroed();
        let mut out: *mut libc::passwd = std::ptr::null_mut();
        let mut buf = vec![0 as libc::c_char; 4096];
        if libc::getpwuid_r(libc::getuid(), &mut pw, buf.as_mut_ptr(), buf.len(), &mut out) == 0 && !out.is_null() && !pw.pw_dir.is_null() {
            let dir = std::ffi::CStr::from_ptr(pw.pw_dir).to_string_lossy().into_owned();
            return Some(PathBuf::from(dir));
        }
    }
    None
}

/// For this program, now: see `real_data_allowed_for`.
pub fn real_data_allowed() -> bool {
    static OK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OK.get_or_init(|| {
        let exe = std::env::current_exe().unwrap_or_default();
        match account_home() {
            Some(acct) => real_data_allowed_for(&exe, &home(), &acct),
            // can't tell whose home this is: only the app itself
            None => exe.to_string_lossy().contains(".app/Contents/MacOS/"),
        }
    })
}

pub fn data_dir() -> PathBuf {
    data_dir_in(&home())
}

/// Older copies of the workspace that sit beside state.json.
fn ours(name: &str) -> bool {
    OURS.contains(&name) || (name.starts_with("state.") && name.ends_with(".json") && name != LEFT_BEHIND)
}

/// Every file under `p` (links left out: a browser profile's lock links point
/// at a running Chrome), as (path relative to `base`, size).
fn files(base: &Path, p: &Path, out: &mut Vec<(PathBuf, u64)>) {
    let Ok(m) = std::fs::symlink_metadata(p) else { return };
    if m.file_type().is_symlink() {
        return;
    }
    if m.is_dir() {
        for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
            files(base, &e.path(), out);
        }
    } else if m.is_file() {
        out.push((p.strip_prefix(base).unwrap_or(p).to_path_buf(), m.len()));
    }
}

/// What the copy will carry: Rookery's own files in the old folder.
fn to_copy(old: &Path) -> Vec<(PathBuf, u64)> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(old).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if ours(&name) {
            files(old, &e.path(), &mut out);
        }
    }
    out.sort();
    out
}

/// What happened, for the chat.
#[derive(Debug, PartialEq)]
pub enum Moved {
    /// Already done, or nothing to do.
    Nothing,
    /// A fresh start: the new folder is made, nothing to copy.
    Fresh,
    Copied { files: usize, bytes: u64 },
    /// Kept the old folder, and why.
    Kept(String),
}

/// Copy Rookery's files from `old` to `new`, check, then switch. `free` is
/// the space left on the disk (None: unknown).
pub fn move_once(old: &Path, new: &Path, free: Option<u64>) -> Moved {
    if new.join(MARKER).is_file() {
        return Moved::Nothing;
    }
    let state = old.join("state.json");
    if !state.is_file() {
        // nothing saved in the old place (a new Mac, or moved already): start here
        if std::fs::create_dir_all(new).is_ok() && std::fs::write(new.join(MARKER), b"fresh\n").is_ok() {
            return Moved::Fresh;
        }
        return Moved::Kept("Rookery couldn't make its own folder, so it still saves in the old one".into());
    }
    if crate::backup::preview(&state).is_none() {
        return Moved::Kept("the saved workspace didn't read, so Rookery left everything where it was".into());
    }
    if new.exists() && std::fs::read_dir(new).map(|mut d| d.next().is_some()).unwrap_or(true) {
        return Moved::Kept(format!("{} already has files in it, so Rookery didn't copy over them", new.display()));
    }
    let list = to_copy(old);
    let bytes: u64 = list.iter().map(|(_, n)| n).sum();
    // room to spare: the copy, plus a margin for the days after
    if let Some(free) = free {
        if free < bytes + 500 * 1024 * 1024 {
            return Moved::Kept(format!("there isn't enough free space to copy {} MB safely", bytes / (1024 * 1024) + 1));
        }
    }
    let part = new.with_extension("partial");
    let _ = std::fs::remove_dir_all(&part); // an earlier attempt that didn't finish
    let failed = |why: String| {
        let _ = std::fs::remove_dir_all(&part);
        Moved::Kept(why)
    };
    for (rel, _) in &list {
        let to = part.join(rel);
        if let Some(d) = to.parent() {
            if std::fs::create_dir_all(d).is_err() {
                return failed(format!("Rookery couldn't make {}", d.display()));
            }
        }
        // std::fs::copy clones on APFS: no extra space until a file changes
        if std::fs::copy(old.join(rel), &to).is_err() {
            return failed(format!("{} didn't copy", rel.display()));
        }
    }
    // the check: the same files at the same sizes, and the workspace reads
    if to_copy(&part) != list {
        return failed("the copy didn't match the original".into());
    }
    if crate::backup::preview(&part.join("state.json")) != crate::backup::preview(&state) {
        return failed("the copied workspace didn't read the same".into());
    }
    if new.exists() {
        let _ = std::fs::remove_dir(new); // empty, checked above
    }
    if std::fs::rename(&part, new).is_err() {
        return failed(format!("Rookery couldn't put its folder at {}", new.display()));
    }
    if std::fs::write(new.join(MARKER), format!("copied from {}\n", old.display())).is_err() {
        return Moved::Kept("Rookery couldn't mark its new folder, so it still uses the old one".into());
    }
    // an older Rookery opened later finds no workspace instead of an old one
    let _ = std::fs::rename(&state, old.join(LEFT_BEHIND));
    Moved::Copied { files: list.len(), bytes }
}

/// At the app's start: move once, with the disk's free space.
pub fn at_start() -> Moved {
    let h = home();
    let new = new_dir_in(&h);
    let old = old_dir_in(&h);
    if new.join(MARKER).is_file() {
        return Moved::Nothing;
    }
    if !old.join("state.json").is_file() {
        return move_once(&old, &new, None); // nothing to copy: start in the new folder
    }
    // hold the old folder while copying, so no routine run saves into it
    // meanwhile; another Rookery (an older build) open on it means not now
    let Some(_hold) = crate::helper::take(&old, crate::helper::APP_LOCK) else {
        return Moved::Kept("another Rookery is open on the old folder; quit it and open this one again to move".into());
    };
    // a routine running in the background saves and stops first
    crate::helper::stop_helper(&old);
    move_once(&old, &new, crate::doctor::free_bytes(&old))
}

/// What to tell the person, if anything.
pub fn said(m: &Moved, new: &Path, old: &Path) -> Option<String> {
    match m {
        Moved::Nothing | Moved::Fresh => None,
        Moved::Copied { files, bytes } => Some(format!(
            "Rookery now keeps its workspace in its own folder, {} ({files} files, {} MB copied). The originals are still in {}, untouched apart from state.json, renamed to {LEFT_BEHIND}.",
            new.display(),
            bytes / (1024 * 1024),
            old.display()
        )),
        Moved::Kept(why) => Some(format!("Rookery still saves in {}: {why}.", old.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rookery-moving-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// An old folder: Rookery's files and OpenBot's side by side.
    fn old_folder(home: &Path) -> PathBuf {
        let old = old_dir_in(home);
        for (p, body) in [
            ("state.json", crate::persist::snapshot_json(&crate::model::App::demo())),
            ("state.before-room-split.json", "{}".to_string()),
            ("backups/state-2026-12-22.json", "{}".to_string()),
            ("snapshots/732/5/manifest.json", "{}".to_string()),
            ("shared/rooms/9/notes.md", "hi".to_string()),
            ("tables/global.db", "db".to_string()),
            ("browser/732/profile/Default/Cookies", "c".repeat(5000)),
            // OpenBot's own
            ("openbot.db", "theirs".to_string()),
            ("logs/main/x.log", "theirs".to_string()),
            ("provider-runtimes/a/bin", "theirs".to_string()),
            ("openbot-setup-v2.json", "{}".to_string()),
        ] {
            let f = old.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, body).unwrap();
        }
        // a running Chrome's lock link: left out
        std::os::unix::fs::symlink("/nowhere", old.join("browser/732/profile/SingletonLock")).unwrap();
        old
    }

    #[test]
    fn rookerys_files_are_copied_checked_and_switched_and_openbots_are_left_alone() {
        let h = scratch("copy");
        let old = old_folder(&h);
        let new = new_dir_in(&h);
        assert_eq!(data_dir_in(&h), old, "before the move: the old folder");
        let m = move_once(&old, &new, Some(u64::MAX));
        assert_eq!(m, Moved::Copied { files: 7, bytes: to_copy(&new).iter().map(|f| f.1).sum() });
        assert_eq!(data_dir_in(&h), new, "after: the new one");
        for p in ["state.json", "state.before-room-split.json", "backups/state-2026-12-22.json", "snapshots/732/5/manifest.json", "shared/rooms/9/notes.md", "tables/global.db", "browser/732/profile/Default/Cookies"] {
            assert!(new.join(p).is_file(), "{p} copied");
        }
        for p in ["openbot.db", "logs", "provider-runtimes", "openbot-setup-v2.json"] {
            assert!(!new.join(p).exists(), "{p} is OpenBot's");
            assert!(old.join(p).exists(), "{p} untouched");
        }
        // the originals stay; only state.json is renamed, so an old build doesn't carry on with it
        assert!(old.join("backups/state-2026-12-22.json").is_file() && old.join("browser/732/profile/Default/Cookies").is_file());
        assert!(!old.join("state.json").exists() && old.join(LEFT_BEHIND).is_file());
        assert!(crate::backup::preview(&new.join("state.json")).is_some());
        assert!(said(&m, &new, &old).unwrap().contains("own folder"));
        // once only
        assert_eq!(move_once(&old, &new, Some(u64::MAX)), Moved::Nothing);
        let _ = std::fs::remove_dir_all(&h);
    }

    #[test]
    fn when_the_copy_cant_be_trusted_the_old_folder_stays_in_use() {
        // not enough room
        let h = scratch("space");
        let old = old_folder(&h);
        let new = new_dir_in(&h);
        assert!(matches!(move_once(&old, &new, Some(1024)), Moved::Kept(w) if w.contains("space")));
        assert_eq!(data_dir_in(&h), old);
        assert!(old.join("state.json").is_file() && !new.exists() && !new.with_extension("partial").exists());
        // a workspace that doesn't read
        std::fs::write(old.join("state.json"), "not json").unwrap();
        assert!(matches!(move_once(&old, &new, Some(u64::MAX)), Moved::Kept(_)));
        assert_eq!(data_dir_in(&h), old);
        // a file that won't copy (unreadable): nothing half-made is left, nothing switches
        std::fs::write(old.join("state.json"), crate::persist::snapshot_json(&crate::model::App::demo())).unwrap();
        let locked = old.join("shared/rooms/9/notes.md");
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        let m = move_once(&old, &new, Some(u64::MAX));
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(matches!(m, Moved::Kept(ref w) if w.contains("didn't copy")), "{m:?}");
        assert!(!new.exists() && !new.with_extension("partial").exists());
        assert!(old.join("state.json").is_file());
        let _ = std::fs::remove_dir_all(&h);
    }

    #[test]
    fn a_new_mac_starts_in_the_new_folder() {
        let h = scratch("fresh");
        let new = new_dir_in(&h);
        assert_eq!(move_once(&old_dir_in(&h), &new, None), Moved::Fresh);
        assert_eq!(data_dir_in(&h), new);
        let _ = std::fs::remove_dir_all(&h);
    }
}

/// By hand, on a scratch copy of a real folder: RR_MOVE_HOME=/private/tmp/...
#[cfg(test)]
#[test]
#[ignore]
fn move_a_scratch_copy_by_hand() {
    let h = PathBuf::from(std::env::var("RR_MOVE_HOME").expect("RR_MOVE_HOME"));
    assert!(h.starts_with("/private/tmp") && std::env::var("HOME").unwrap() == h.display().to_string(), "a scratch HOME only");
    let t = std::time::Instant::now();
    let m = at_start();
    println!("{m:?} in {:?}", t.elapsed());
    println!("{}", said(&m, &new_dir_in(&h), &old_dir_in(&h)).unwrap_or_default());
    println!("data_dir now: {}", data_dir().display());
    println!("again: {:?}", at_start());
}

#[cfg(test)]
mod guard_tests {
    use super::*;
    #[test]
    fn only_the_app_or_a_scratch_home_may_use_the_real_folders() {
        let me = Path::new("/Users/d");
        let app = Path::new("/Applications/Rookery.app/Contents/MacOS/rookery");
        let built = Path::new("/Users/d/openbot/app/target/release/rookery");
        let test = Path::new("/tmp/t/release/deps/rookery-0a1b2c");
        assert!(real_data_allowed_for(app, me, me));
        assert!(!real_data_allowed_for(built, me, me));
        assert!(!real_data_allowed_for(test, me, me));
        // a scratch home is fine for any build
        assert!(real_data_allowed_for(built, Path::new("/tmp/scratch-home"), me));
        // a bundle that merely sits somewhere is still the app
        assert!(real_data_allowed_for(Path::new("/Users/d/openbot/app/dist/Rookery.app/Contents/MacOS/rookery"), me, me));
        // but not a home that only looks different
        assert!(!real_data_allowed_for(built, Path::new("/Users/d/"), me));
    }
}
