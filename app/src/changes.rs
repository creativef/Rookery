// Rookery — see what a run changed, and undo it.
//
// Before a run, the agent's folder gets a safety copy: every file cloned
// (APFS clonefile, so it costs almost no space) into
// <data>/snapshots/<agent>/<run>/before/. Big rebuildable folders
// (node_modules, target, .venv, .git…) are skipped and named as skipped.
// After the run, what changed is worked out and kept, with the changed
// files' new versions cloned into after/. The chat shows a "Changes" card
// under the answer; from it the person can read a diff, restore one file, or
// undo the whole run. Undo never overwrites newer work silently: a file that
// changed again since the run is named, and only restored when the person
// says so. The last N copies per agent are kept (Settings, default 20).

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Folders that are rebuilt, not written: never copied, never compared.
pub const SKIP: [&str; 10] = ["node_modules", "target", ".venv", "venv", ".git", ".rookery-tmp", "__pycache__", ".next", ".build", "DerivedData"];
/// Past this, a run gets no safety copy (and says so).
pub const MAX_FILES: usize = 20_000;
pub const MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// How many safety copies an agent keeps by default.
pub const KEEP_DEFAULT: usize = 20;
pub const KEEP_CHOICES: [usize; 4] = [5, 20, 50, 100];

// ------------------------------------------------------------------ where

thread_local! {
    static ROOT: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    /// Runs under way: agent id -> (run id, its folder).
    static PENDING: RefCell<HashMap<u64, (u64, PathBuf)>> = RefCell::new(HashMap::new());
    static CACHE: RefCell<HashMap<(u64, u64), Option<Summary>>> = RefCell::new(HashMap::new());
    /// Diffs worked out for the sheet: (agent, run, path).
    static DIFFS: RefCell<HashMap<(u64, u64, String), Option<Vec<Row>>>> = RefCell::new(HashMap::new());
}

/// Tests (and pictures) keep their copies in a folder of their own.
pub fn set_root(p: PathBuf) {
    ROOT.with(|r| *r.borrow_mut() = Some(p));
    CACHE.with(|c| c.borrow_mut().clear());
    DIFFS.with(|c| c.borrow_mut().clear());
}

/// Where undo copies are kept (one folder per agent id).
pub fn root_dir() -> PathBuf {
    root()
}

fn root() -> PathBuf {
    if let Some(p) = ROOT.with(|r| r.borrow().clone()) {
        return p;
    }
    if cfg!(test) || crate::demo_only() {
        // never the real data folder from a test, --try or a picture
        return std::env::temp_dir().join(format!("rookery-test-snapshots-{}", std::process::id()));
    }
    crate::persist::data_dir().join("snapshots")
}

/// Tests that don't ask for safety copies (set_root) get none, so a fake
/// engine writing its notes doesn't add cards they don't expect.
fn wanted() -> bool {
    !cfg!(test) || ROOT.with(|r| r.borrow().is_some())
}

fn run_dir(agent: u64, run: u64) -> PathBuf {
    root().join(agent.to_string()).join(run.to_string())
}

// ------------------------------------------------------------------ records

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Debug)]
pub enum Kind {
    Added,
    Modified,
    Deleted,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct FileChange {
    pub path: String,
    pub kind: Kind,
    /// Lines added and removed (0 and 0 for a binary file).
    pub added: usize,
    pub removed: usize,
    pub binary: bool,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug, Default)]
pub struct Summary {
    pub agent: u64,
    pub run: u64,
    pub folder: String,
    pub files: Vec<FileChange>,
    /// Folders left out of the copy.
    pub skipped: Vec<String>,
    /// Files put back (or, for added ones, moved aside) by Undo.
    #[serde(default)]
    pub undone: Vec<String>,
    /// Git's history moved during the run (a commit, a branch change); undo
    /// doesn't touch that.
    #[serde(default)]
    pub git_moved: bool,
}

impl Summary {
    pub fn totals(&self) -> (usize, usize) {
        self.files.iter().fold((0, 0), |(a, r), f| (a + f.added, r + f.removed))
    }
    pub fn all_undone(&self) -> bool {
        !self.files.is_empty() && self.files.iter().all(|f| self.undone.contains(&f.path))
    }
}

#[derive(Serialize, Deserialize, Default)]
struct Manifest {
    folder: String,
    /// path -> (size, modified ns)
    files: BTreeMap<String, (u64, i128)>,
    skipped: Vec<String>,
    /// How long git's own log was, when the folder is in a repository.
    #[serde(default)]
    git: Option<u64>,
}

// ------------------------------------------------------------------ walking

/// The length of git's log of where HEAD has been, for the repository the
/// folder is in. It grows with every commit and branch change. Read only.
fn git_log(folder: &Path) -> Option<u64> {
    let dot = folder.ancestors().map(|d| d.join(".git")).find(|p| p.exists())?;
    let dir = if dot.is_dir() {
        dot
    } else {
        // a worktree or submodule: a file that says where the folder is
        let to = std::fs::read_to_string(&dot).ok()?.trim().strip_prefix("gitdir:")?.trim().to_string();
        dot.parent()?.join(to)
    };
    Some(std::fs::metadata(dir.join("logs/HEAD")).map_or(0, |m| m.len()))
}

fn stamp(m: &std::fs::Metadata) -> (u64, i128) {
    let t = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos() as i128).unwrap_or(0);
    (m.len(), t)
}

/// Every file under `folder` (relative paths), the folders skipped, and
/// whether it went past the caps.
pub(crate) fn walk(folder: &Path) -> (BTreeMap<String, (u64, i128)>, Vec<String>, bool) {
    let mut files = BTreeMap::new();
    let mut skipped = Vec::new();
    let mut bytes = 0u64;
    let mut stack = vec![folder.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            let p = e.path();
            let rel = p.strip_prefix(folder).unwrap_or(&p).to_string_lossy().to_string();
            if ft.is_dir() {
                let name = e.file_name().to_string_lossy().to_string();
                if SKIP.contains(&name.as_str()) {
                    skipped.push(rel);
                } else {
                    stack.push(p);
                }
            } else if ft.is_file() {
                if let Ok(m) = e.metadata() {
                    let s = stamp(&m);
                    bytes += s.0;
                    files.insert(rel, s);
                    if files.len() > MAX_FILES || bytes > MAX_BYTES {
                        return (files, skipped, true);
                    }
                }
            }
            // links are left alone: following them could reach outside the folder
        }
    }
    skipped.sort();
    (files, skipped, false)
}

/// A copy that costs nothing on APFS; a plain copy elsewhere.
pub(crate) fn clone_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(d) = to.parent() {
        std::fs::create_dir_all(d)?;
    }
    if to.exists() {
        std::fs::remove_file(to)?;
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::ffi::OsStrExt;
        let a = std::ffi::CString::new(from.as_os_str().as_bytes()).map_err(std::io::Error::other)?;
        let b = std::ffi::CString::new(to.as_os_str().as_bytes()).map_err(std::io::Error::other)?;
        if unsafe { libc::clonefile(a.as_ptr(), b.as_ptr(), 0) } == 0 {
            return Ok(());
        }
    }
    std::fs::copy(from, to).map(|_| ())
}

fn same_bytes(a: &Path, b: &Path) -> bool {
    match (std::fs::read(a), std::fs::read(b)) {
        (Ok(x), Ok(y)) => x == y,
        (Err(_), Err(_)) => true,
        _ => false,
    }
}

// ------------------------------------------------------------------ before and after

/// Take the safety copy before a run. Returns a note for the chat when there
/// is none (folder too big), or when folders were left out.
pub fn begin(agent: u64, run: u64, folder: &Path, keep: usize) -> Option<String> {
    PENDING.with(|p| p.borrow_mut().remove(&agent));
    if !wanted() || !folder.is_dir() {
        return None;
    }
    let (files, skipped, too_big) = walk(folder);
    if too_big {
        return Some(format!(
            "This folder is too big for a safety copy (over {} files or {} GB), so this run can't be undone from Rookery.",
            MAX_FILES,
            MAX_BYTES / (1024 * 1024 * 1024)
        ));
    }
    let dir = run_dir(agent, run);
    let _ = std::fs::remove_dir_all(&dir);
    for rel in files.keys() {
        if clone_file(&folder.join(rel), &dir.join("before").join(rel)).is_err() {
            // a file that vanished or can't be read: compared as best we can
        }
    }
    let m = Manifest { folder: folder.to_string_lossy().to_string(), files, skipped, git: git_log(folder) };
    if std::fs::create_dir_all(&dir).is_err() || std::fs::write(dir.join("manifest.json"), serde_json::to_vec(&m).unwrap_or_default()).is_err() {
        return Some("Couldn't make a safety copy of the folder, so this run can't be undone from Rookery.".into());
    }
    PENDING.with(|p| p.borrow_mut().insert(agent, (run, folder.to_path_buf())));
    prune(agent, keep);
    None
}

/// The run ended (finished, failed or stopped): what changed. None when
/// nothing did, or there was no safety copy.
pub fn finish(agent: u64) -> Option<Summary> {
    let (run, folder) = PENDING.with(|p| p.borrow_mut().remove(&agent))?;
    let dir = run_dir(agent, run);
    let m: Manifest = serde_json::from_slice(&std::fs::read(dir.join("manifest.json")).ok()?).ok()?;
    let (now, _, _) = walk(&folder);
    let mut files = Vec::new();
    for (rel, s) in &now {
        match m.files.get(rel) {
            None => files.push(change(&dir, &folder, rel, Kind::Added)),
            Some(old) if old != s && !same_bytes(&dir.join("before").join(rel), &folder.join(rel)) => files.push(change(&dir, &folder, rel, Kind::Modified)),
            _ => {}
        }
    }
    for rel in m.files.keys() {
        if !now.contains_key(rel) {
            files.push(change(&dir, &folder, rel, Kind::Deleted));
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let s = Summary { agent, run, folder: m.folder, files, skipped: m.skipped, undone: Vec::new(), git_moved: m.git.is_some() && m.git != git_log(&folder) };
    if s.files.is_empty() {
        // nothing to keep: the copy goes
        let _ = std::fs::remove_dir_all(&dir);
        return None;
    }
    // the run's own versions, so later work can be told apart from it
    for f in &s.files {
        if f.kind != Kind::Deleted {
            let _ = clone_file(&folder.join(&f.path), &dir.join("after").join(&f.path));
        }
    }
    save(&s);
    Some(s)
}

fn change(dir: &Path, folder: &Path, rel: &str, kind: Kind) -> FileChange {
    let before = if kind == Kind::Added { None } else { std::fs::read(dir.join("before").join(rel)).ok() };
    let after = if kind == Kind::Deleted { None } else { std::fs::read(folder.join(rel)).ok() };
    let text = |b: &Option<Vec<u8>>| b.as_ref().map_or(Some(String::new()), |v| as_text(v));
    match (text(&before), text(&after)) {
        (Some(a), Some(b)) => {
            let (added, removed) = counts(&diff(&lines(&a), &lines(&b)));
            FileChange { path: rel.into(), kind, added, removed, binary: false }
        }
        _ => FileChange { path: rel.into(), kind, added: 0, removed: 0, binary: true },
    }
}

/// Text we can show: valid UTF-8 with no NUL in it.
fn as_text(b: &[u8]) -> Option<String> {
    if b.len() > 4 * 1024 * 1024 || b.iter().take(8192).any(|&c| c == 0) {
        return None;
    }
    String::from_utf8(b.to_vec()).ok()
}

fn lines(s: &str) -> Vec<&str> {
    if s.is_empty() {
        Vec::new()
    } else {
        s.split_inclusive('\n').collect()
    }
}

fn save(s: &Summary) {
    let dir = run_dir(s.agent, s.run);
    let _ = std::fs::write(dir.join("changes.json"), serde_json::to_vec(s).unwrap_or_default());
    CACHE.with(|c| c.borrow_mut().insert((s.agent, s.run), Some(s.clone())));
}

/// What a run changed, if its copy is still kept.
pub fn load(agent: u64, run: u64) -> Option<Summary> {
    if let Some(s) = CACHE.with(|c| c.borrow().get(&(agent, run)).cloned()) {
        return s;
    }
    let s: Option<Summary> = std::fs::read(run_dir(agent, run).join("changes.json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
    CACHE.with(|c| c.borrow_mut().insert((agent, run), s.clone()));
    s
}

/// Keep the newest `keep` copies of one agent's runs.
/// A deleted agent's safety copies, all of them.
pub fn forget_agent(agent: u64) {
    PENDING.with(|p| p.borrow_mut().remove(&agent));
    CACHE.with(|c| c.borrow_mut().retain(|k, _| k.0 != agent));
    DIFFS.with(|c| c.borrow_mut().retain(|k, _| k.0 != agent));
    let _ = std::fs::remove_dir_all(root().join(agent.to_string()));
}

pub fn prune(agent: u64, keep: usize) {
    let dir = root().join(agent.to_string());
    let Ok(rd) = std::fs::read_dir(&dir) else { return };
    let mut runs: Vec<u64> = rd.flatten().filter_map(|e| e.file_name().to_string_lossy().parse().ok()).collect();
    runs.sort_unstable();
    let keep = keep.max(1);
    if runs.len() > keep {
        for r in &runs[..runs.len() - keep] {
            let _ = std::fs::remove_dir_all(dir.join(r.to_string()));
            CACHE.with(|c| c.borrow_mut().remove(&(agent, *r)));
        }
    }
}

// ------------------------------------------------------------------ diff

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    Same,
    Add,
    Del,
}

/// Myers' diff on lines: the shortest list of keeps, adds and deletes.
pub fn diff(a: &[&str], b: &[&str]) -> Vec<(Op, usize)> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let max = (n + m) as usize;
    if max == 0 {
        return Vec::new();
    }
    // too different to diff in good time: all out, all in. The search keeps
    // a row per step, so it stops at about 4 million cells (32 MB).
    let all_out = || {
        let mut v: Vec<(Op, usize)> = (0..a.len()).map(|i| (Op::Del, i)).collect();
        v.extend((0..b.len()).map(|j| (Op::Add, j)));
        v
    };
    let steps = (4_000_000 / (2 * max + 2)).max(1) as isize;
    let off = max as isize;
    let mut v = vec![0isize; 2 * max + 2];
    let mut trace: Vec<Vec<isize>> = Vec::new();
    'outer: for d in 0..=(max as isize) {
        if d > steps {
            return all_out();
        }
        trace.push(v.clone());
        let mut k = -d;
        while k <= d {
            let i = (k + off) as usize;
            let mut x = if k == -d || (k != d && v[i - 1] < v[i + 1]) { v[i + 1] } else { v[i - 1] + 1 };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[i] = x;
            if x >= n && y >= m {
                trace.push(v.clone());
                break 'outer;
            }
            k += 2;
        }
    }
    // walk back
    let mut out = Vec::new();
    let (mut x, mut y) = (n, m);
    for d in (1..trace.len() as isize - 1).rev() {
        let v = &trace[d as usize];
        let k = x - y;
        let i = (k + off) as usize;
        let prev_k = if k == -d || (k != d && v[i - 1] < v[i + 1]) { k + 1 } else { k - 1 };
        let prev_x = v[(prev_k + off) as usize];
        let prev_y = prev_x - prev_k;
        while x > prev_x && y > prev_y {
            x -= 1;
            y -= 1;
            out.push((Op::Same, x as usize));
        }
        if x == prev_x {
            y -= 1;
            out.push((Op::Add, y as usize));
        } else {
            x -= 1;
            out.push((Op::Del, x as usize));
        }
    }
    while x > 0 && y > 0 {
        x -= 1;
        y -= 1;
        out.push((Op::Same, x as usize));
    }
    out.reverse();
    out
}

fn counts(ops: &[(Op, usize)]) -> (usize, usize) {
    ops.iter().fold((0, 0), |(a, r), (o, _)| match o {
        Op::Add => (a + 1, r),
        Op::Del => (a, r + 1),
        Op::Same => (a, r),
    })
}

/// One line of a diff, ready to draw.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    /// "@@ lines 10-24 @@"
    Hunk(String),
    Same(usize, String),
    Add(usize, String),
    Del(usize, String),
}

/// What to show for one file: None for a binary file (or one no longer kept).
pub fn file_diff(s: &Summary, path: &str) -> Option<Vec<Row>> {
    // a run's copies never change, so the sheet works a diff out once, not every frame
    let key = (s.agent, s.run, path.to_string());
    if let Some(r) = DIFFS.with(|d| d.borrow().get(&key).cloned()) {
        return r;
    }
    let r = work_out_diff(s, path);
    DIFFS.with(|d| {
        let mut d = d.borrow_mut();
        if d.len() > 40 {
            d.clear();
        }
        d.insert(key, r.clone());
    });
    r
}

fn work_out_diff(s: &Summary, path: &str) -> Option<Vec<Row>> {
    let f = s.files.iter().find(|f| f.path == path)?;
    if f.binary {
        return None;
    }
    let dir = run_dir(s.agent, s.run);
    let before = if f.kind == Kind::Added { String::new() } else { as_text(&std::fs::read(dir.join("before").join(path)).ok()?)? };
    let after = if f.kind == Kind::Deleted { String::new() } else { as_text(&std::fs::read(dir.join("after").join(path)).ok()?)? };
    let (a, b) = (lines(&before), lines(&after));
    Some(rows(&a, &b, &diff(&a, &b), 3))
}

/// Unified rows with `ctx` unchanged lines around each change.
fn rows(a: &[&str], b: &[&str], ops: &[(Op, usize)], ctx: usize) -> Vec<Row> {
    let near: Vec<bool> = {
        let changed: Vec<bool> = ops.iter().map(|(o, _)| *o != Op::Same).collect();
        (0..ops.len()).map(|k| (k.saturating_sub(ctx)..(k + ctx + 1).min(ops.len())).any(|j| changed[j])).collect()
    };
    let mut out = Vec::new();
    let (mut la, mut lb) = (0usize, 0usize);
    let mut gap = true;
    for (k, (o, idx)) in ops.iter().enumerate() {
        let shown = near[k];
        if shown && gap {
            out.push(Row::Hunk(format!("line {}", lb + 1)));
        }
        gap = !shown;
        let t = |s: &str| s.trim_end_matches('\n').to_string();
        match o {
            Op::Same => {
                la += 1;
                lb += 1;
                if shown {
                    out.push(Row::Same(lb, t(a[*idx])));
                }
            }
            Op::Del => {
                la += 1;
                out.push(Row::Del(la, t(a[*idx])));
            }
            Op::Add => {
                lb += 1;
                out.push(Row::Add(lb, t(b[*idx])));
            }
        }
    }
    out
}

// ------------------------------------------------------------------ undo

/// Files that changed again after the run (by a later run or by hand):
/// restoring them would lose that newer work.
pub fn conflicts(s: &Summary, only: Option<&str>) -> Vec<String> {
    let folder = Path::new(&s.folder);
    let dir = run_dir(s.agent, s.run);
    s.files
        .iter()
        .filter(|f| only.is_none_or(|p| p == f.path) && !s.undone.contains(&f.path))
        .filter(|f| match f.kind {
            Kind::Deleted => folder.join(&f.path).exists(),
            _ => !same_bytes(&dir.join("after").join(&f.path), &folder.join(&f.path)),
        })
        .map(|f| f.path.clone())
        .collect()
}

/// Put files back as they were before the run: one file, or all of them.
/// Files the run added are moved aside into the copy, not deleted. With
/// `force` false, nothing is touched while `conflicts` names any file.
pub fn undo(agent: u64, run: u64, only: Option<&str>, force: bool) -> Result<usize, Vec<String>> {
    let Some(mut s) = load(agent, run) else { return Err(Vec::new()) };
    let clash = conflicts(&s, only);
    if !clash.is_empty() && !force {
        return Err(clash);
    }
    let folder = PathBuf::from(&s.folder);
    let dir = run_dir(agent, run);
    let stamp = crate::routines::now();
    let mut done = 0;
    for f in s.files.clone() {
        if only.is_some_and(|p| p != f.path) || s.undone.contains(&f.path) {
            continue;
        }
        let here = folder.join(&f.path);
        // whatever is there now is kept in the copy first
        if here.exists() {
            let _ = clone_file(&here, &dir.join(format!("replaced-{stamp}")).join(&f.path));
        }
        let ok = match f.kind {
            Kind::Added => std::fs::remove_file(&here).is_ok() || !here.exists(),
            Kind::Modified | Kind::Deleted => clone_file(&dir.join("before").join(&f.path), &here).is_ok(),
        };
        if ok {
            s.undone.push(f.path.clone());
            done += 1;
        }
    }
    save(&s);
    Ok(done)
}

// ------------------------------------------------------------------ in the chat

/// The text a Changes message carries: which agent's run.
pub fn tag(agent: u64, run: u64) -> String {
    format!("{agent}:{run}")
}

pub fn parse_tag(t: &str) -> Option<(u64, u64)> {
    let (a, r) = t.split_once(':')?;
    Some((a.parse().ok()?, r.parse().ok()?))
}

/// A one-line summary for the chat's text (exports, search, accessibility).
pub fn line(s: &Summary) -> String {
    let (a, r) = s.totals();
    let n = s.files.len();
    format!("Changed {n} file{} (+{a} \u{2212}{r})", if n == 1 { "" } else { "s" })
}

// ------------------------------------------------------------------ tests

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rookery-changes-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn setup(name: &str) -> PathBuf {
        let base = temp(name);
        set_root(base.join("snapshots"));
        let f = base.join("folder");
        std::fs::create_dir_all(f.join("src")).unwrap();
        std::fs::create_dir_all(f.join("node_modules/pkg")).unwrap();
        std::fs::write(f.join("src/main.rs"), "fn main() {\n    println!(\"hi\");\n}\n").unwrap();
        std::fs::write(f.join("notes.md"), "one\ntwo\nthree\n").unwrap();
        std::fs::write(f.join("old.txt"), "bye\n").unwrap();
        std::fs::write(f.join("node_modules/pkg/index.js"), "x").unwrap();
        f
    }

    /// The run: one file edited, one added, one deleted, one binary.
    fn agent_works(f: &Path) {
        std::thread::sleep(std::time::Duration::from_millis(5));
        std::fs::write(f.join("notes.md"), "one\nTWO\nthree\nfour\n").unwrap();
        std::fs::write(f.join("src/new.rs"), "pub fn x() {}\n").unwrap();
        std::fs::remove_file(f.join("old.txt")).unwrap();
        std::fs::write(f.join("pic.bin"), [0u8, 1, 2, 3]).unwrap();
        std::fs::write(f.join("node_modules/pkg/index.js"), "changed").unwrap();
    }

    #[test]
    fn a_run_shows_what_it_added_changed_and_deleted_and_skips_rebuilt_folders() {
        let f = setup("see");
        assert_eq!(begin(7, 100, &f, 20), None);
        agent_works(&f);
        let s = finish(7).expect("changes");
        let kinds: Vec<(&str, Kind)> = s.files.iter().map(|x| (x.path.as_str(), x.kind)).collect();
        assert_eq!(kinds, [("notes.md", Kind::Modified), ("old.txt", Kind::Deleted), ("pic.bin", Kind::Added), ("src/new.rs", Kind::Added)]);
        let notes = &s.files[0];
        assert_eq!((notes.added, notes.removed), (2, 1));
        assert!(s.files[2].binary);
        assert_eq!(s.skipped, ["node_modules"], "named as skipped, never compared");
        assert_eq!(load(7, 100), Some(s.clone()));
        let rows = file_diff(&s, "notes.md").unwrap();
        assert!(rows.contains(&Row::Del(2, "two".into())) && rows.contains(&Row::Add(2, "TWO".into())) && rows.contains(&Row::Add(4, "four".into())));
        assert_eq!(file_diff(&s, "pic.bin"), None, "binaries show as changed, no diff");
        assert_eq!(line(&s), "Changed 4 files (+3 \u{2212}2)");
    }

    #[test]
    fn undo_puts_the_folder_back_and_keeps_what_it_replaced() {
        let f = setup("undo");
        begin(8, 200, &f, 20);
        agent_works(&f);
        finish(8).unwrap();
        assert_eq!(undo(8, 200, Some("notes.md"), false), Ok(1));
        assert_eq!(std::fs::read_to_string(f.join("notes.md")).unwrap(), "one\ntwo\nthree\n");
        assert_eq!(undo(8, 200, None, false), Ok(3));
        assert_eq!(std::fs::read_to_string(f.join("old.txt")).unwrap(), "bye\n");
        assert!(!f.join("src/new.rs").exists() && !f.join("pic.bin").exists());
        assert!(load(8, 200).unwrap().all_undone());
        // the run's versions were kept in the copy, not lost
        let kept = std::fs::read_dir(run_dir(8, 200)).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("replaced-"));
        assert!(kept);
    }

    #[test]
    fn undo_never_overwrites_newer_work_without_asking() {
        let f = setup("clash");
        begin(9, 300, &f, 20);
        agent_works(&f);
        finish(9).unwrap();
        // a later run (or the person) edits the same file
        std::fs::write(f.join("notes.md"), "newer work\n").unwrap();
        assert_eq!(undo(9, 300, None, false), Err(vec!["notes.md".to_string()]));
        assert_eq!(std::fs::read_to_string(f.join("notes.md")).unwrap(), "newer work\n", "nothing touched");
        assert!(f.join("src/new.rs").exists(), "not even the files without a clash");
        // other files can still go back one by one
        assert_eq!(undo(9, 300, Some("old.txt"), false), Ok(1));
        // and the person can say yes
        assert_eq!(undo(9, 300, Some("notes.md"), true), Ok(1));
        assert_eq!(std::fs::read_to_string(f.join("notes.md")).unwrap(), "one\ntwo\nthree\n");
    }

    #[test]
    fn a_run_that_changes_nothing_leaves_no_card_and_old_copies_are_pruned() {
        let f = setup("prune");
        for run in 1..=5u64 {
            begin(11, run, &f, 3);
            std::fs::write(f.join(format!("f{run}.txt")), "x").unwrap();
            finish(11).unwrap();
        }
        let left: Vec<u64> = std::fs::read_dir(root().join("11")).unwrap().flatten().filter_map(|e| e.file_name().to_string_lossy().parse().ok()).collect();
        assert_eq!(left.len(), 3);
        assert!(load(11, 1).is_none() && load(11, 5).is_some());
        begin(11, 6, &f, 3);
        assert_eq!(finish(11), None, "nothing changed");
        assert!(!run_dir(11, 6).exists());
    }

    #[test]
    fn the_diff_is_the_shortest_one() {
        let a = ["a\n", "b\n", "c\n", "d\n"];
        let b = ["a\n", "c\n", "d\n", "e\n"];
        assert_eq!(counts(&diff(&a, &b)), (1, 1));
        assert_eq!(counts(&diff(&[], &b)), (4, 0));
        assert_eq!(counts(&diff(&a, &a)), (0, 0));
    }

    #[test]
    fn a_big_rewrite_is_diffed_quickly_and_a_small_change_in_a_big_file_exactly() {
        // a 6,000-line file rewritten whole: it used to take gigabytes
        let old: Vec<String> = (0..6000).map(|i| format!("old {i}\n")).collect();
        let new: Vec<String> = (0..6000).map(|i| format!("new {i}\n")).collect();
        let (a, b): (Vec<&str>, Vec<&str>) = (old.iter().map(String::as_str).collect(), new.iter().map(String::as_str).collect());
        let t = std::time::Instant::now();
        assert_eq!(counts(&diff(&a, &b)), (6000, 6000));
        assert!(t.elapsed() < std::time::Duration::from_millis(100), "{:?}", t.elapsed());
        // one line changed in the same big file: still the exact diff
        let mut c = a.clone();
        c[3000] = "changed\n";
        assert_eq!(counts(&diff(&a, &c)), (1, 1));
    }
}
