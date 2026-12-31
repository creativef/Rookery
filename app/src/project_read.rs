//! Listing, reading and searching a project's files for a Codex run that
//! can't run commands: its command tool is also its only way to read.
//!
//! Only inside the project's folder and the folders the person opened to the
//! team. Every path is resolved before it's judged, so dots and links can't
//! lead out. Files that look like they hold keys are held back, and key-like
//! values are taken out of what's read.

use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::changes::SKIP;
use crate::model::App;
use crate::providers::Provider;

pub const TOOLS: [&str; 3] = ["list_files", "read_file", "search_files"];
/// A bigger file isn't read.
pub const FILE_MAX: u64 = 20 * 1024 * 1024;
/// One answer, with room for its last line: all of it fits in the project's
/// record, where a tester's quotes are looked up.
const ANSWER: usize = 11_500;
/// Files a search looks in, and how big they may be.
const SEARCH_FILES: usize = 20_000;
const SEARCH_MAX: u64 = 2 * 1024 * 1024;
const SEARCH_TIME: Duration = Duration::from_secs(20);
const PICTURES: [&str; 8] = ["png", "jpg", "jpeg", "gif", "webp", "heic", "bmp", "tiff"];

/// What to tell a run that has no command tool.
pub fn how(codex: bool, reads_only: bool) -> String {
    if !codex {
        return "In this project you have no way to run commands, because the person said no to them. Your tools for reading, searching and changing files work as always.".into();
    }
    let change = if reads_only { "" } else { " Change files with apply_patch." };
    format!("In this project you have no way to run commands, because the person said no to them. Use Rookery's own tools to look round: list_files, read_file and search_files (from the rookery server; they work in the project's folder and in folders the person opened to the team).{change} Look at pictures with view_image.")
}

pub fn tools() -> Vec<Value> {
    let path = |d: &str| json!({"type": "string", "description": d});
    vec![
        json!({
            "name": "list_files",
            "description": "List the files in the project's folder, or in one folder in it, with their sizes.",
            "inputSchema": {"type": "object", "properties": {"path": path("The folder, relative to the project's folder. Leave it out for all of it")}}
        }),
        json!({
            "name": "read_file",
            "description": "Read a text file in the project's folder. A long file comes in parts: the last line of the answer says where to go on.",
            "inputSchema": {"type": "object", "properties": {
                "path": path("The file, relative to the project's folder"),
                "from_line": {"type": "integer", "description": "The first line to read. Default 1"},
                "lines": {"type": "integer", "description": "How many lines at most"}
            }, "required": ["path"]}
        }),
        json!({
            "name": "search_files",
            "description": "Find the lines that hold some words, in the project's text files. Plain words, no patterns; capitals don't matter.",
            "inputSchema": {"type": "object", "properties": {
                "text": {"type": "string", "description": "What to look for"},
                "path": path("Only in this file or folder")
            }, "required": ["text"]}
        }),
    ]
}

/// One call. `roots` are the folders within reach, the project's first.
pub fn run(roots: &[PathBuf], tool: &str, args: &Value) -> Result<String, String> {
    let real: Vec<PathBuf> = roots.iter().filter_map(|r| r.canonicalize().ok()).collect();
    if real.is_empty() || real.len() != roots.len() && roots[0].canonicalize().is_err() {
        return Err("The project's folder isn't there.".into());
    }
    let r = Reach(real);
    let path = args["path"].as_str().unwrap_or("").trim();
    match tool {
        "list_files" => r.list(path),
        "read_file" => r.read(path, number(&args["from_line"]).unwrap_or(1).max(1), number(&args["lines"]).unwrap_or(usize::MAX)),
        "search_files" => r.search(args["text"].as_str().unwrap_or("").trim(), path),
        other => Err(format!("Rookery has no tool called {other}.")),
    }
}

fn number(v: &Value) -> Option<usize> {
    v.as_u64().or_else(|| v.as_str().and_then(|t| t.trim().parse().ok())).map(|n| n as usize)
}

struct Reach(Vec<PathBuf>);

impl Reach {
    /// The real place a path means, and only when it's within reach.
    fn place(&self, path: &str) -> Result<PathBuf, String> {
        // the same words whether something is there or not
        let no = || format!("{} isn't in the project's folder.", crate::truncate(path, 200));
        let p = self.0[0].join(path).canonicalize().map_err(|_| no())?;
        let root = self.0.iter().find(|r| p.starts_with(r)).ok_or_else(no)?;
        match held(p.strip_prefix(root).unwrap_or(&p)) {
            true => Err(format!("{} is held back: it looks like it holds keys or passwords. Do without it, or say in your answer what you need from it.", crate::truncate(path, 200))),
            false => Ok(p),
        }
    }

    /// Relative in the project's own folder, whole elsewhere.
    fn shown(&self, p: &Path) -> String {
        p.strip_prefix(&self.0[0]).unwrap_or(p).display().to_string()
    }

    fn list(&self, path: &str) -> Result<String, String> {
        let dir = self.place(path)?;
        if !dir.is_dir() {
            return Err(format!("{path} is a file. Read it with read_file."));
        }
        let mut out = String::new();
        let mut n = 0;
        let whole = walk(&dir, &mut |p, size| {
            let row = match size {
                Some(s) if held(p.strip_prefix(&dir).unwrap_or(p)) => format!("{} ({}, held back: may hold keys)\n", self.shown(p), size_of(s)),
                Some(s) => format!("{} ({})\n", self.shown(p), size_of(s)),
                None => format!("{}/ (not listed)\n", self.shown(p)),
            };
            if out.chars().count() + row.chars().count() > ANSWER {
                return false;
            }
            out.push_str(&row);
            n += 1;
            true
        });
        if n == 0 {
            out.push_str("It's empty.\n");
        }
        if !whole {
            out.push_str("[There's more. List one folder at a time.]\n");
        }
        if path.is_empty() && self.0.len() > 1 {
            out.push_str(&format!("[Also within reach: {}]\n", self.0[1..].iter().map(|r| r.display().to_string()).collect::<Vec<_>>().join(", ")));
        }
        Ok(out)
    }

    fn read(&self, path: &str, from: usize, lines: usize) -> Result<String, String> {
        if path.is_empty() {
            return Err("Say which file.".into());
        }
        let p = self.place(path)?;
        let m = std::fs::metadata(&p).map_err(|e| format!("{path}: {e}"))?;
        if m.is_dir() {
            return Err(format!("{path} is a folder. Use list_files."));
        }
        // never a pipe or a device: opening one could wait for ever
        if !m.is_file() {
            return Err(format!("{path} isn't a file."));
        }
        if m.len() > FILE_MAX {
            return Err(format!("{path} is too big to read here ({}). Find the lines you need with search_files, if it's under 2 MB, or do without it.", size_of(m.len())));
        }
        if p.extension().is_some_and(|e| PICTURES.contains(&e.to_string_lossy().to_lowercase().as_str())) {
            return Err(format!("{path} is a picture. Look at it with view_image, by this path: {}", p.display()));
        }
        let text = text_of(&p).ok_or_else(|| format!("{path} isn't text ({}).", size_of(m.len())))?;
        let (text, taken) = crate::guard::scrub(&text);
        let all: Vec<&str> = text.lines().collect();
        if from > all.len().max(1) {
            return Err(format!("{path} has {} lines.", all.len()));
        }
        let mut out = String::new();
        let mut used = 0;
        let mut next = from;
        for l in all.iter().skip(from - 1).take(lines) {
            let len = l.chars().count() + 1;
            if used + len > ANSWER - 300 {
                if used > 0 {
                    break;
                }
                // one line longer than an answer, such as squeezed code
                out.push_str(&l.chars().take(ANSWER - 400).collect::<String>());
                out.push_str("\u{2026} (this line is longer, and cut here)\n");
                next += 1;
                break;
            }
            out.push_str(l);
            out.push('\n');
            used += len;
            next += 1;
        }
        let mut end = Vec::new();
        if next <= all.len() {
            end.push(format!("Lines {from} to {} of {}. Go on with from_line {next}.", next - 1, all.len()));
        }
        if taken > 0 {
            end.insert(0, format!("{taken} value{} that looked like a key {} removed.", if taken == 1 { "" } else { "s" }, if taken == 1 { "was" } else { "were" }));
        }
        if !end.is_empty() {
            out.push_str(&format!("[{}]", end.join(" ")));
        } else if out.is_empty() {
            out.push_str("[The file is empty.]");
        }
        Ok(out)
    }

    fn search(&self, text: &str, path: &str) -> Result<String, String> {
        if text.is_empty() {
            return Err("Say what to look for.".into());
        }
        let want = text.to_lowercase();
        let places = if path.is_empty() { self.0.clone() } else { vec![self.place(path)?] };
        let begin = Instant::now();
        let mut out = String::new();
        let mut looked = 0;
        let mut whole = true;
        for place in places {
            whole &= walk(&place, &mut |p, size| {
                let Some(size) = size else { return true };
                let rel = p.strip_prefix(&place).unwrap_or(p);
                if size > SEARCH_MAX || held(rel) {
                    return true;
                }
                looked += 1;
                if looked > SEARCH_FILES || begin.elapsed() > SEARCH_TIME {
                    return false;
                }
                let Some(t) = text_of(p).filter(|t| t.to_lowercase().contains(&want)) else { return true };
                for (k, l) in crate::guard::scrub(&t).0.lines().enumerate().filter(|(_, l)| l.to_lowercase().contains(&want)) {
                    let row = format!("{}:{}: {}\n", self.shown(p), k + 1, crate::truncate(l.trim(), 240));
                    if out.chars().count() + row.chars().count() > ANSWER {
                        return false;
                    }
                    out.push_str(&row);
                }
                true
            });
        }
        if out.is_empty() {
            out = format!("Nothing found for \u{201c}{}\u{201d}.\n", crate::truncate(text, 100));
        }
        if !whole {
            out.push_str("[It stopped here; there may be more. Look in one folder, or for more exact words.]\n");
        }
        Ok(out)
    }
}

/// A name, or a folder on the way, that keys are kept under.
fn held(rel: &Path) -> bool {
    rel.file_name().is_some_and(|n| crate::roomfiles::is_secret_name(&n.to_string_lossy())) || rel.components().any(|c| matches!(c, Component::Normal(n) if matches!(n.to_str(), Some(".ssh" | ".aws" | ".gnupg" | "Keychains" | ".kube" | ".docker"))))
}

fn text_of(p: &Path) -> Option<String> {
    let b = std::fs::read(p).ok()?;
    (!b.iter().take(8192).any(|c| *c == 0)).then(|| String::from_utf8_lossy(&b).into_owned())
}

fn size_of(n: u64) -> String {
    match n {
        0..=1023 => format!("{n} bytes"),
        1024..=1_048_575 => format!("{} KB", n / 1024),
        _ => format!("{:.1} MB", n as f64 / 1_048_576.0),
    }
}

/// Every file under a place, in order, without following links. Folders that
/// are rebuilt come with no size and aren't gone into. False: it was stopped.
fn walk(at: &Path, each: &mut dyn FnMut(&Path, Option<u64>) -> bool) -> bool {
    if at.is_file() {
        return each(at, std::fs::metadata(at).ok().map(|m| m.len()));
    }
    let mut rows: Vec<std::fs::DirEntry> = std::fs::read_dir(at).into_iter().flatten().flatten().collect();
    rows.sort_by_key(|e| e.file_name());
    for e in rows {
        let Ok(t) = e.file_type() else { continue };
        let go = if t.is_dir() {
            if SKIP.contains(&e.file_name().to_string_lossy().as_ref()) { each(&e.path(), None) } else { walk(&e.path(), each) }
        } else if t.is_file() {
            each(&e.path(), e.metadata().ok().map(|m| m.len()))
        } else {
            true
        };
        if !go {
            return false;
        }
    }
    true
}

impl App {
    /// The folders this agent's run may read with these tools, when it's a
    /// Codex step in a project where the person said no to commands.
    pub(crate) fn file_roots(&self, agent: u64) -> Option<Vec<PathBuf>> {
        let p = self.projects.run_for(self.running_job(agent)?)?;
        let codex = self.agent_by_id(agent)?.provider == Provider::Codex;
        (p.no_commands && codex).then(|| std::iter::once(p.folder).chain(p.dirs).collect())
    }
}
