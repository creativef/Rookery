//! A project's folder: where it is, what goes in it, the copies of what the
//! person added, the fingerprints behind proven lines, and the files Rookery
//! writes so everything can be read without Rookery (plan.md, needs-you.md,
//! report.md, proof/).
//!
//! In a folder Rookery made, those sit beside `work/`. In a folder the person
//! already had, they all go in one subfolder, `rookery-project/`, so theirs
//! stays as tidy as it was.

use std::path::{Path, PathBuf};

use crate::projects::*;

/// The subfolder that holds Rookery's papers in the person's own folder.
pub const DESK: &str = "rookery-project";
/// Copied for a project at most.
const COPY_FILES: usize = 5_000;
const COPY_BYTES: u64 = 1024 * 1024 * 1024;
/// Where a key the person gives goes: read by code, not put in a message.
pub const KEYS: &str = ".env.from-you";
/// A file bigger than this is fingerprinted by its size and its ends.
const WHOLE: u64 = 16 * 1024 * 1024;

#[cfg(test)]
thread_local! {
    pub static TEST_ROOT: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Where new project folders are made: ~/Rookery. Never the real one from a
/// test, a picture or --try.
pub fn root() -> PathBuf {
    #[cfg(test)]
    {
        if let Some(r) = TEST_ROOT.with(|r| r.borrow().clone()) {
            return r;
        }
        return std::env::temp_dir().join(format!("rookery-test-projects-{}", std::process::id()));
    }
    #[allow(unreachable_code)]
    if crate::demo_only() {
        return std::env::temp_dir().join("rookery-demo-projects");
    }
    #[allow(unreachable_code)]
    crate::engines::expand_home("~/Rookery")
}

/// Rookery's own copies of the person's folders from before.
fn before_root() -> PathBuf {
    if cfg!(test) || crate::demo_only() {
        return root().join(".before");
    }
    #[allow(unreachable_code)]
    crate::persist::data_dir().join("projects")
}

/// A folder for a new project that isn't taken yet.
pub fn free_folder(name: &str) -> PathBuf {
    let slug = match crate::roomfiles::slug(name).as_str() {
        "room" => "project".to_string(),
        s => s.to_string(),
    };
    let base = root();
    let mut p = base.join(&slug);
    let mut n = 2;
    while p.exists() {
        p = base.join(format!("{slug}-{n}"));
        n += 1;
    }
    p
}

/// Why a folder can't be used for a project, if it can't.
pub fn folder_problem(p: &Path) -> Option<String> {
    if p.as_os_str().is_empty() {
        return Some("Pick a folder first.".into());
    }
    if !p.is_dir() {
        return Some("That folder isn't there any more.".into());
    }
    if crate::engines::too_broad(p) {
        return Some("That's too wide: pick a folder inside it, not your whole home folder or disk.".into());
    }
    let hidden = p.components().any(|c| matches!(c, std::path::Component::Normal(n) if [".ssh", ".gnupg", ".aws", "Keychains"].contains(&n.to_string_lossy().as_ref())));
    if hidden {
        return Some("That folder holds keys, so agents never work there.".into());
    }
    None
}

/// "~/Rookery/mug-shop".
pub fn show(p: &Path) -> String {
    let home = PathBuf::from(std::env::var("HOME").unwrap_or_default());
    match p.strip_prefix(&home) {
        Ok(r) if !home.as_os_str().is_empty() => format!("~/{}", r.display()),
        _ => p.display().to_string(),
    }
}

/// What a file is, in a word or two.
pub fn kind_word(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("").to_lowercase().as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "heic" | "svg" | "psd" | "ai" | "tiff" => "Picture",
        "xlsx" | "xls" | "csv" | "numbers" | "tsv" => "Spreadsheet",
        "pdf" => "PDF",
        "doc" | "docx" | "txt" | "md" | "pages" | "rtf" => "Document",
        "key" | "ppt" | "pptx" => "Slides",
        "mp4" | "mov" | "mp3" | "wav" | "m4a" | "webm" => "Sound or video",
        "zip" | "gz" | "tar" | "7z" => "Archive",
        "js" | "ts" | "py" | "rs" | "html" | "css" | "json" | "swift" | "sql" => "Code",
        _ => "File",
    }
}

/// Look at something the person wants to add. Err says why it can't be;
/// a name that looks like a key comes back as `Err("secret:…")`.
pub fn look_at(p: &Path, secret_ok: bool) -> Result<Input, String> {
    let name = crate::roomfiles::clean_name(&p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
    let meta = std::fs::metadata(p).map_err(|_| format!("{name} isn't there any more."))?;
    if meta.is_dir() {
        if let Some(why) = folder_problem(p) {
            return Err(why);
        }
        let (files, _, too_big) = crate::changes::walk(p);
        let bytes: u64 = files.values().map(|f| f.0).sum();
        if too_big || files.len() > COPY_FILES || bytes > COPY_BYTES {
            return Err(format!("{name} is too big to copy (over {COPY_FILES} files or 1 GB). Pick a smaller folder inside it."));
        }
        let n = files.len();
        return Ok(Input { name, kind: InputKind::Folder, from: p.to_string_lossy().to_string(), copy: String::new(), about: format!("{n} file{}", if n == 1 { "" } else { "s" }), used_for: String::new(), may_change: false, before: String::new() });
    }
    if !meta.is_file() {
        return Err(format!("{name} isn't a file."));
    }
    if meta.len() > COPY_BYTES {
        return Err(format!("{name} is over 1 GB, which is too big to copy."));
    }
    if !secret_ok && (crate::roomfiles::is_secret_name(&name) || crate::guard::secret_file(p).is_some()) {
        return Err(format!("secret:{name}"));
    }
    Ok(Input { about: format!("{}, {}", kind_word(&name), crate::model::human_bytes(meta.len())), name, kind: InputKind::File, from: p.to_string_lossy().to_string(), copy: String::new(), used_for: String::new(), may_change: false, before: String::new() })
}

/// A web address the person typed, made whole.
pub fn link(text: &str) -> Result<Input, String> {
    let t = text.trim();
    let url = if t.starts_with("https://") || t.starts_with("http://") { t.to_string() } else { format!("https://{t}") };
    let host = url.split("://").nth(1).unwrap_or("").split(['/', '?', '#']).next().unwrap_or("");
    let fine = host.contains('.') && !host.starts_with('.') && !host.ends_with('.') && !host.contains('@') && !t.contains(char::is_whitespace);
    if !fine {
        return Err("That doesn't look like a web address.".into());
    }
    Ok(Input { name: host.trim_start_matches("www.").to_string(), kind: InputKind::Link, from: url, copy: String::new(), about: "Link".into(), used_for: String::new(), may_change: false, before: String::new() })
}

/// Copy a folder, leaving out the rebuildable ones, links, and files that
/// look like keys. Says what it left out.
fn copy_folder(from: &Path, to: &Path, leave_secrets: bool) -> Result<Vec<String>, String> {
    let (files, _, too_big) = crate::changes::walk(from);
    if too_big {
        return Err("The folder is too big to copy.".into());
    }
    std::fs::create_dir_all(to).map_err(|e| format!("Couldn't make {}: {e}", show(to)))?;
    let mut held = Vec::new();
    for rel in files.keys() {
        let name = rel.rsplit('/').next().unwrap_or(rel);
        if leave_secrets && (crate::roomfiles::is_secret_name(name) || crate::guard::secret_file(&from.join(rel)).is_some()) {
            held.push(rel.clone());
            continue;
        }
        crate::changes::clone_file(&from.join(rel), &to.join(rel)).map_err(|e| format!("Couldn't copy {rel}: {e}"))?;
    }
    Ok(held)
}

fn free(dir: &Path, name: &str) -> PathBuf {
    let mut p = dir.join(name);
    let mut n = 2;
    while p.exists() {
        p = match name.rsplit_once('.') {
            Some((s, e)) if !s.is_empty() => dir.join(format!("{s} ({n}).{e}")),
            _ => dir.join(format!("{name} ({n})")),
        };
        n += 1;
    }
    p
}

/// FNV-1a: the same in every build, unlike the standard library's.
fn hash(bytes: &[u8], mut h: u64) -> u64 {
    for b in bytes {
        h = (h ^ *b as u64).wrapping_mul(0x100000001b3);
    }
    h
}

pub fn print_of(folder: &Path, rel: &str) -> Option<Print> {
    use std::io::{Read, Seek, SeekFrom};
    let p = folder.join(rel);
    let meta = std::fs::metadata(&p).ok().filter(|m| m.is_file())?;
    let at = modified(&meta);
    let mut h = 0xcbf29ce484222325;
    if meta.len() <= WHOLE {
        h = hash(&std::fs::read(&p).ok()?, h);
    } else {
        let mut f = std::fs::File::open(&p).ok()?;
        let mut buf = vec![0u8; 1 << 20];
        f.read_exact(&mut buf).ok()?;
        h = hash(&buf, h);
        f.seek(SeekFrom::End(-(1 << 20))).ok()?;
        f.read_exact(&mut buf).ok()?;
        h = hash(&buf, h);
    }
    Some(Print { path: rel.to_string(), len: meta.len(), at, hash: h })
}

fn modified(m: &std::fs::Metadata) -> i64 {
    m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as i64)
}

impl Project {
    /// Where Rookery's papers for this project are.
    pub fn desk(&self) -> PathBuf {
        if self.own_folder {
            self.folder.join(DESK)
        } else {
            self.folder.clone()
        }
    }
    fn desk_rel(&self) -> &'static str {
        if self.own_folder {
            "rookery-project/"
        } else {
            ""
        }
    }
    /// Where the team puts what it makes, as the prompts say it.
    pub fn work_rel(&self) -> &'static str {
        if self.own_folder {
            "."
        } else {
            "work"
        }
    }

    /// Rookery's own papers, not the team's work.
    pub fn paper(&self, rel: &str) -> bool {
        let Some(r) = rel.strip_prefix(self.desk_rel()) else { return false };
        r.starts_with("proof/") || matches!(r, "plan.md" | "needs-you.md" | "report.md")
    }
    fn given(&self, rel: &str) -> bool {
        rel.strip_prefix(self.desk_rel()).is_some_and(|r| r.starts_with("from-you/"))
    }
    /// A file whose change says nothing about the work itself: Finder's
    /// notes, logs, and what running or testing the work writes.
    fn noise(&self, rel: &str) -> bool {
        let name = rel.rsplit('/').next().unwrap_or(rel);
        name == ".DS_Store" || name == KEYS || name.ends_with(".log") || name.ends_with(".tmp") || name.ends_with("~") || self.outputs.iter().any(|o| o == rel)
    }

    /// The team's own files.
    pub fn work_files(&self) -> Vec<String> {
        let (files, _, _) = crate::changes::walk(&self.folder);
        files.into_keys().filter(|r| !self.paper(r) && !self.given(r) && !self.noise(r)).collect()
    }

    /// Fingerprints for a line being proven: what was built for it and what
    /// the tester read; everything, when that says too little.
    pub fn prints_for(&self, n: u32, steps: &[Step]) -> Vec<Print> {
        let Some(i) = self.item(n) else { return Vec::new() };
        let mut v: Vec<String> = i.files.iter().filter(|f| !self.paper(f) && !self.noise(f)).cloned().collect();
        for f in files_read(&self.folder, steps) {
            if !v.contains(&f) && !self.paper(&f) && !self.noise(&f) {
                v.push(f);
            }
        }
        if i.full || v.is_empty() {
            for f in self.work_files() {
                if !v.contains(&f) {
                    v.push(f);
                }
            }
        }
        // in a folder the team may change where it is, nobody records which
        // line a file belongs to, so all of it counts for every line
        for d in self.inputs.iter().filter(|i| i.may_change && i.kind == InputKind::Folder).map(|i| PathBuf::from(&i.from)) {
            v.extend(crate::changes::walk(&d).0.into_keys().filter(|f| !self.noise(f)).map(|f| d.join(f).to_string_lossy().to_string()));
        }
        v.iter().filter_map(|f| print_of(&self.folder, f)).collect()
    }

    /// Files that differ from when a line was proven. Refreshes the shortcut
    /// for files only touched, not changed.
    pub fn moved_on(&mut self, n: u32) -> Vec<String> {
        let (folder, outputs) = (self.folder.clone(), self.outputs.clone());
        let full = self.item(n).is_some_and(|i| i.full);
        let work = if full { self.work_files() } else { Vec::new() };
        let Some(proof) = self.item_mut(n).and_then(|i| i.proof.as_mut()) else { return Vec::new() };
        let mut out = Vec::new();
        for p in proof.prints.iter_mut().filter(|p| !outputs.contains(&p.path)) {
            match std::fs::metadata(folder.join(&p.path)) {
                Ok(m) if m.len() == p.len && modified(&m) == p.at => {}
                Ok(_) => match print_of(&folder, &p.path) {
                    Some(new) if new.hash == p.hash && new.len == p.len => p.at = new.at,
                    _ => out.push(p.path.clone()),
                },
                Err(_) => out.push(p.path.clone()),
            }
        }
        // the full run stands for everything: a new file counts too
        out.extend(work.into_iter().filter(|w| !proof.prints.iter().any(|p| p.path == *w)));
        out
    }

    /// Make the folder and its parts, and Rookery's copy of a folder the
    /// person already had.
    pub fn make_folder(&mut self) -> Result<(), String> {
        if self.own_folder {
            if let Some(why) = folder_problem(&self.folder) {
                return Err(why);
            }
        } else {
            std::fs::create_dir_all(self.folder.join("work")).map_err(|e| format!("Couldn't make {}: {e}", show(&self.folder)))?;
        }
        let desk = self.desk();
        for d in ["from-you", "proof"] {
            std::fs::create_dir_all(desk.join(d)).map_err(|e| format!("Couldn't make {}: {e}", show(&desk.join(d))))?;
        }
        Ok(())
    }

    /// Before the first change: keep the person's own folder as it is now.
    pub fn keep_before(&mut self) -> Result<(), String> {
        let root = before_root().join(self.id.to_string());
        if self.own_folder && self.before.is_empty() {
            let to = root.join("folder");
            copy_folder(&self.folder, &to, false)?;
            self.before = to.to_string_lossy().to_string();
        }
        for (k, i) in self.inputs.iter_mut().enumerate() {
            if i.may_change && i.kind == InputKind::Folder && i.before.is_empty() {
                let to = root.join(format!("{}-{}", k + 1, crate::roomfiles::slug(&i.name)));
                copy_folder(Path::new(&i.from), &to, false)?;
                i.before = to.to_string_lossy().to_string();
            }
        }
        Ok(())
    }

    /// Copy what the person added into `from-you/`. The originals are only
    /// read. Returns the names of files left out because they look like keys.
    pub fn bring_in(&mut self) -> Result<Vec<String>, String> {
        let dir = self.desk().join("from-you");
        let mut held = Vec::new();
        for i in self.inputs.iter_mut().filter(|i| i.copy.is_empty()) {
            match i.kind {
                InputKind::Link => {}
                InputKind::File => {
                    let to = free(&dir, &i.name);
                    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                    crate::changes::clone_file(Path::new(&i.from), &to).map_err(|e| format!("Couldn't copy {}: {e}", i.name))?;
                    i.copy = to.to_string_lossy().to_string();
                }
                InputKind::Folder => {
                    let to = free(&dir, &i.name);
                    held.extend(copy_folder(Path::new(&i.from), &to, true)?.into_iter().map(|f| format!("{}/{f}", i.name)));
                    i.copy = to.to_string_lossy().to_string();
                }
            }
        }
        Ok(held)
    }

    /// A file that goes with an answer: copied in, like everything given.
    /// Returns its path in the folder.
    pub fn attach(&mut self, from: &Path) -> Result<String, String> {
        let x = look_at(from, false).map_err(|e| if e.starts_with("secret:") { "That looks like a key or password, so it wasn't added.".to_string() } else { e })?;
        self.inputs.push(Input { used_for: "Sent with an answer".into(), ..x });
        let k = self.inputs.len() - 1;
        if let Err(e) = self.bring_in() {
            self.inputs.remove(k);
            return Err(e);
        }
        let copy = PathBuf::from(&self.inputs[k].copy);
        Ok(copy.strip_prefix(&self.folder).unwrap_or(&copy).display().to_string())
    }

    /// Take something back out: only Rookery's copy goes, and only from
    /// inside this project's `from-you/`.
    pub fn take_out(&mut self, k: usize) {
        if k >= self.inputs.len() {
            return;
        }
        let i = self.inputs.remove(k);
        let copy = PathBuf::from(&i.copy);
        let dir = self.desk().join("from-you");
        if !i.copy.is_empty() && copy.parent() == Some(dir.as_path()) {
            let _ = if copy.is_dir() { std::fs::remove_dir_all(&copy) } else { std::fs::remove_file(&copy) };
        }
    }

    /// The list of what the person gave, for prompts.
    pub fn given_list(&self) -> String {
        if self.inputs.is_empty() {
            return "The person gave no files to start from.".into();
        }
        let row = |i: &Input| {
            let what = if i.used_for.is_empty() { String::new() } else { format!(". For: {}", i.used_for) };
            match i.kind {
                InputKind::Link => format!("- {} (a web page to look at){what}", i.from),
                InputKind::Folder if i.may_change => format!("- {} (a folder of the person's, {}; the team may change files there){what}", i.from, i.about),
                _ => {
                    let rel = Path::new(&i.copy).strip_prefix(&self.folder).map(|r| r.display().to_string()).unwrap_or_else(|_| i.name.clone());
                    format!("- {rel} ({}, a copy to read; don't change it){what}", i.about)
                }
            }
        };
        format!("What the person gave to start from:\n{}", self.inputs.iter().map(row).collect::<Vec<_>>().join("\n"))
    }

    // -------------------------------------------------------- the papers

    fn write(&self, name: &str, text: &str) {
        if self.folder.as_os_str().is_empty() || !self.folder.is_dir() {
            return;
        }
        let p = self.desk().join(name);
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(p, text);
    }

    pub fn write_plan(&self, name_of: &dyn Fn(u64) -> String) {
        let mut t = format!("# {}\n\n{}\n\nLed by {}. Spend at most ${:.2}. Checks in: {}.\n\n## Done means\n\n", self.name, self.goal, name_of(self.chief), self.max_usd, self.check.words().to_lowercase());
        let mut stage = 0;
        for (k, i) in self.items.iter().enumerate() {
            if self.staged() && i.stage != stage {
                stage = i.stage;
                t.push_str(&format!("{}### Stage {stage}: {}\n\n", if k == 0 { "" } else { "\n" }, self.stage_name(stage)));
            }
            let who = if i.judge { format!("Built by {}. You say whether it's right.", name_of(i.builder)) } else { format!("Built by {}, tested by {}.", name_of(i.builder), name_of(i.tester)) };
            t.push_str(&format!("{}. {}{}\n   How it's tested: {}\n   {who}\n", k + 1, i.text, if i.st == St::LeftOut { " (left out)" } else { "" }, i.test));
        }
        t.push_str("\n## The team\n\n");
        t.push_str(&format!("- {}: runs the project and builds nothing\n", name_of(self.chief)));
        for m in &self.team {
            t.push_str(&format!("- {}: {}\n", name_of(m.agent), m.job));
        }
        let tried: Vec<_> = self.trials.iter().filter(|t| !t.found.open()).collect();
        if !tried.is_empty() {
            t.push_str("\n## What Rookery tried before the start\n\n");
            for x in tried {
                t.push_str(&format!("- {}{}: {}. {}\n", if x.agent == 0 { String::new() } else { format!("{}, ", name_of(x.agent)) }, x.need.words(), x.found.words().to_lowercase(), x.why));
            }
        }
        if !self.known().is_empty() {
            t.push_str(&format!("\n## What you decided\n{}", self.known().trim_start().trim_start_matches("What the person has decided:")));
        }
        if !self.history.is_empty() {
            t.push_str("\n## What you said yes to\n\n");
            for (at, h) in &self.history {
                t.push_str(&format!("- {}: {h}\n", day_time(*at)));
            }
        }
        self.write("plan.md", &t);
    }

    pub fn write_needs(&self) {
        let mut t = String::from("# Needs you\n\n");
        let mut n = 0;
        for a in self.open_asks() {
            n += 1;
            t.push_str(&format!("## {}\n\n{}\n", a.title, a.why));
            if a.minutes > 0 {
                t.push_str(&format!("\nAbout {} minutes.\n", a.minutes));
            }
            if let Wish::Look(tell) = &a.wish {
                t.push_str(&format!("\nTell the team: {}\n", if tell.is_empty() { "what you saw" } else { tell }));
            }
            for (k, s) in a.steps.iter().enumerate() {
                t.push_str(&format!("{}{}. {s}\n", if k == 0 { "\n" } else { "" }, k + 1));
            }
            t.push('\n');
        }
        for h in &self.hires {
            n += 1;
            t.push_str(&format!("## Nobody here can {}\n\n{}\n\nChoose in Rookery who does it: a new agent, someone you have, or nobody.\n\n", h.skill, h.why));
        }
        if n == 0 {
            t.push_str("Nothing right now.\n");
        }
        let done: Vec<&Ask> = self.asks.iter().filter(|a| a.answer.is_some()).collect();
        if !done.is_empty() {
            t.push_str("\n## Done\n\n");
            for a in done {
                t.push_str(&format!("- {}: {}\n", a.title, a.answer.clone().unwrap_or_default()));
            }
        }
        self.write("needs-you.md", &t);
    }

    pub fn proof_name(&self, n: u32) -> String {
        let text = self.item(n).map(|i| i.text.clone()).unwrap_or_default();
        format!("proof/{n:02}-{}.md", crate::roomfiles::slug(&crate::truncate(&text, 48)).trim_end_matches(['-', '\u{2026}']))
    }

    pub fn write_proof(&self, n: u32, name_of: &dyn Fn(u64) -> String) {
        let Some((i, p)) = self.item(n).and_then(|i| i.proof.as_ref().map(|p| (i, p))) else { return };
        let by = if p.by == 0 { "you".to_string() } else { name_of(p.by) };
        let mut t = format!("# {}\n\nProven {} by {by}. Made by {}.\n\n", i.text, day_time(p.at), i.by.iter().map(|b| name_of(*b)).collect::<Vec<_>>().join(", "));
        for c in &p.checks {
            t.push_str(&format!("- {} {}\n", c.did, c.saw));
        }
        if !p.steps.is_empty() {
            t.push_str("\nWhat Rookery recorded while it was tested. The agents didn't write this part.\n");
            for s in &p.steps {
                t.push_str(&format!("\n{} {}\n\n```\n{}\n```\n", s.what, s.detail, s.out.replace("```", "'''")));
            }
        }
        self.write(&self.proof_name(n), &t);
    }

    pub fn write_report(&self, name_of: &dyn Fn(u64) -> String) {
        let Some(r) = &self.report else { return };
        let mut t = format!("# {}: report\n\n{}. {}.\n\n## What you have now\n\n{}\n\n## Left for you\n\n", self.name, self.score(), day_time(r.at), r.have);
        if r.left.is_empty() {
            t.push_str("Nothing.\n");
        }
        for y in &r.left {
            t.push_str(&format!("### {}\n\n{}\n", y.title, y.why));
            for (k, s) in y.steps.iter().enumerate() {
                t.push_str(&format!("{}. {s}\n", k + 1));
            }
            t.push('\n');
        }
        t.push_str("\n## What nobody has tested\n\n");
        for u in &r.untested {
            t.push_str(&format!("- {u}\n"));
        }
        t.push_str("\n## What it cost\n\n");
        for u in &self.used {
            t.push_str(&format!("- {}: {}\n", name_of(u.agent), used_words(u)));
        }
        self.write("report.md", &t);
    }
}

/// "$1.20", "300k tokens", or both.
pub fn used_words(u: &Used) -> String {
    let money = |x: f64| crate::spend::money(x).replace("US$", "$");
    match (u.usd > 0.0, u.tokens > 0) {
        (true, true) => format!("{} and {} tokens", money(u.usd), crate::spend::short_tokens(u.tokens)),
        (false, true) => format!("{} tokens", crate::spend::short_tokens(u.tokens)),
        _ => money(u.usd),
    }
}

/// "2026-12-29 21:40".
pub fn day_time(at: i64) -> String {
    let t = crate::routines::local(at);
    format!("{}-{:02}-{:02} {:02}:{:02}", t.year + 1900, t.mon + 1, t.mday, t.hour, t.min)
}
