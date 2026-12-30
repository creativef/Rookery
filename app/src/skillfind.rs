//! Every skill on this Mac, found when an agent needs one.
//!
//! The engines' own skill menus put every skill's description in front of
//! the model on every turn (about 11k tokens here). Agents that Rookery
//! starts get no menu; instead they search with `find_skill` and load one
//! with `use_skill`, and Rookery itself suggests a few likely skills for a
//! job by matching words, with no model call.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// What the agent passes to use_skill: the skill's name, or
    /// `plugin:name` for a plugin's skill (as Claude Code names them).
    pub name: String,
    pub description: String,
    /// "your skills", "your Codex skills" or "plugin <name>".
    pub source: String,
    /// The skill's folder; its SKILL.md and any files it refers to.
    pub dir: PathBuf,
}

/// The folders skills live in, with where each one came from. Plugin
/// skills come from the plugins Claude Code has installed: synced ones, and
/// the newest version of each one in the plugin cache.
fn roots(home: &Path) -> Vec<(PathBuf, String, Option<String>)> {
    let mut out = vec![
        (home.join(".claude/skills"), "your skills".to_string(), None),
        (home.join(".agents/skills"), "your Codex skills".to_string(), None),
    ];
    let plugins = home.join(".claude/plugins");
    // synced/<account>/<plugin>/skills
    for account in dirs(&plugins.join("synced")) {
        for plugin in dirs(&account) {
            let name = file_name(&plugin);
            out.push((plugin.join("skills"), format!("plugin {name}"), Some(name)));
        }
    }
    // cache/<marketplace>/<plugin>/<version>/skills: the newest version
    for market in dirs(&plugins.join("cache")) {
        for plugin in dirs(&market) {
            let newest = dirs(&plugin).into_iter().max_by_key(|v| modified(v));
            if let Some(v) = newest {
                let name = file_name(&plugin);
                out.push((v.join("skills"), format!("plugin {name}"), Some(name)));
            }
        }
    }
    // the Claude app's plugins (its own skills, and its copies of yours)
    let mut found = Vec::new();
    plugin_dirs(&home.join("Library/Application Support/Claude/local-agent-mode-sessions"), 4, &mut found);
    for p in found {
        let name = plugin_name(&p);
        out.push((p.join("skills"), format!("plugin {name}"), Some(name)));
    }
    out
}

/// Folders up to `depth` below `p` that hold a plugin (.claude-plugin/plugin.json).
fn plugin_dirs(p: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    for d in dirs(p) {
        if d.join(".claude-plugin/plugin.json").is_file() {
            out.push(d);
        } else if depth > 1 {
            plugin_dirs(&d, depth - 1, out);
        }
    }
}

/// A plugin's name from its plugin.json, else its folder's.
fn plugin_name(p: &Path) -> String {
    std::fs::read_to_string(p.join(".claude-plugin/plugin.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("name").and_then(|n| n.as_str()).map(str::to_string))
        .filter(|n| !n.is_empty() && !n.contains(['/', '\\']))
        .unwrap_or_else(|| file_name(p))
}

fn dirs(p: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(p) else { return Vec::new() };
    let mut v: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir() && !file_name(p).starts_with('.')).collect();
    v.sort();
    v
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

fn modified(p: &Path) -> SystemTime {
    std::fs::metadata(p).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH)
}

/// Every skill under `home`, each name once (your own copy wins).
pub fn scan_in(home: &Path) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for (root, source, plugin) in roots(home) {
        for dir in dirs(&root) {
            let file = dir.join("SKILL.md");
            let Ok(meta) = std::fs::metadata(&file) else { continue };
            if !meta.is_file() || meta.len() > 256 * 1024 {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&file) else { continue };
            let Some((name, description)) = crate::skills::read_header(&text) else { continue };
            let base = if name.is_empty() { file_name(&dir) } else { name };
            let name = match &plugin {
                Some(p) => format!("{p}:{base}"),
                None => base.clone(),
            };
            // the same skill twice (your copy and a plugin's, or two
            // homes) is listed once: your own copy comes first and wins
            if out.iter().any(|e| e.name.eq_ignore_ascii_case(&name) || (plugin.is_some() && e.name.eq_ignore_ascii_case(&base))) {
                continue;
            }
            out.push(Entry { name, description, source: source.clone(), dir });
        }
    }
    out
}

// ------------------------------------------------------------------ matching

/// Words too common in tasks and skill descriptions to tell skills apart.
const STOP: &[&str] = &[
    "a", "an", "and", "any", "are", "as", "at", "be", "by", "can", "do", "does", "for", "from", "get", "give", "has", "have", "how", "i", "if", "in",
    "into", "is", "it", "its", "just", "me", "my", "not", "of", "on", "one", "or", "our", "out", "so", "that", "the", "their", "them", "then", "there",
    "these", "this", "to", "up", "us", "use", "used", "uses", "using", "want", "was", "we", "what", "when", "where", "which", "who", "why", "will",
    "with", "you", "your", "skill", "skills", "user", "users", "asks", "ask", "asked", "make", "makes", "making", "create", "creates", "build",
    "builds", "new", "help", "helps", "task", "tasks", "work", "works", "thing", "things", "also", "all", "about", "every", "other", "than",
    "only", "like", "such", "some", "more", "most", "very", "should", "would", "could", "may", "might", "must", "need", "needs", "please",
    "reply", "short", "sentence", "say", "tell", "write", "find", "look", "see", "run", "runs", "file", "files", "folder", "first", "then", "after",
    "before", "each", "per", "via", "etc", "e", "g", "eg", "ie", "s", "t", "no", "yes", "same", "own", "way", "ways", "good", "best", "lot",
];

fn stem(w: &str) -> String {
    // "merge" and "merging" meet at "merg"
    let w = &stem_suffix(w);
    match w.strip_suffix('e') {
        Some(b) if b.len() > 3 => b.to_string(),
        _ => w.to_string(),
    }
}

fn stem_suffix(w: &str) -> String {
    for suf in ["ing", "ies", "es", "ed", "s"] {
        // "pdfs" -> "pdf": a plain s comes off a 4-letter word too
        if w.len() > suf.len() + if suf == "s" { 2 } else { 3 } {
            if let Some(b) = w.strip_suffix(suf) {
                return if suf == "ies" { format!("{b}y") } else { b.to_string() };
            }
        }
    }
    w.to_string()
}

pub fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 1 && !STOP.contains(w) && !w.chars().all(|c| c.is_ascii_digit()))
        .map(stem)
        .collect()
}

/// The skill index: what was found, and word counts for ranking (BM25).
pub struct Index {
    pub entries: Vec<Entry>,
    docs: Vec<HashMap<String, f32>>,
    names: Vec<Vec<String>>,
    lens: Vec<f32>,
    df: HashMap<String, usize>,
    avg: f32,
}

impl Index {
    pub fn new(entries: Vec<Entry>) -> Index {
        let mut docs = Vec::new();
        let mut names = Vec::new();
        let mut lens = Vec::new();
        let mut df: HashMap<String, usize> = HashMap::new();
        for e in &entries {
            let nm = words(&e.name.replace([':', '-', '_'], " "));
            let mut tf: HashMap<String, f32> = HashMap::new();
            // a word in the name counts three times
            for w in &nm {
                *tf.entry(w.clone()).or_default() += 3.0;
            }
            for w in words(&e.description) {
                *tf.entry(w).or_default() += 1.0;
            }
            for w in tf.keys() {
                *df.entry(w.clone()).or_default() += 1;
            }
            lens.push(tf.values().sum::<f32>());
            docs.push(tf);
            names.push(nm);
        }
        let avg = if lens.is_empty() { 1.0 } else { lens.iter().sum::<f32>() / lens.len() as f32 };
        Index { entries, docs, names, lens, df, avg: avg.max(1.0) }
    }

    /// Each skill's score for `query`, with how many different query words
    /// it matched and whether one of them is in its name. Best first.
    pub fn rank(&self, query: &str) -> Vec<(usize, f32, usize, bool)> {
        let mut q = words(query);
        q.sort();
        q.dedup();
        let n = self.entries.len() as f32;
        let (k1, b) = (1.2_f32, 0.75_f32);
        let mut out = Vec::new();
        for (i, tf) in self.docs.iter().enumerate() {
            let mut score = 0.0;
            let mut hits = 0;
            let mut in_name = false;
            for w in &q {
                let Some(f) = tf.get(w) else { continue };
                let df = *self.df.get(w).unwrap_or(&1) as f32;
                let idf = ((n - df + 0.5) / (df + 0.5) + 1.0).ln();
                score += idf * f * (k1 + 1.0) / (f + k1 * (1.0 - b + b * self.lens[i] / self.avg));
                hits += 1;
                in_name |= self.names[i].contains(w);
            }
            if hits > 0 {
                out.push((i, score, hits, in_name));
            }
        }
        out.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        out
    }

    /// The top matches for a search, any strength.
    pub fn find(&self, query: &str, n: usize) -> Vec<&Entry> {
        self.rank(query).into_iter().take(n).map(|(i, ..)| &self.entries[i]).collect()
    }

    /// The few skills worth suggesting for a job: a word of the skill's
    /// name in the task, or a strong match on two or more words, and close
    /// to the best. Nothing when nothing fits.
    pub fn suggest(&self, task: &str) -> Vec<&Entry> {
        let ranked = self.rank(task);
        let Some(best) = ranked.first().map(|r| r.1) else { return Vec::new() };
        ranked
            .into_iter()
            .filter(|&(_, s, hits, in_name)| s >= SUGGEST_MIN && (in_name || hits >= 2))
            .filter(|&(_, s, ..)| s >= best * 0.6)
            .take(3)
            .map(|(i, ..)| &self.entries[i])
            .collect()
    }

    pub fn get(&self, name: &str) -> Option<&Entry> {
        let n = name.trim().trim_start_matches('/');
        self.entries
            .iter()
            .find(|e| e.name.eq_ignore_ascii_case(n))
            // `impeccable` finds `impeccable:impeccable` when only a plugin has it
            .or_else(|| self.entries.iter().find(|e| e.name.rsplit(':').next().is_some_and(|b| b.eq_ignore_ascii_case(n))))
            .or_else(|| self.entries.iter().find(|e| file_name(&e.dir).eq_ignore_ascii_case(n)))
    }
}

/// A suggestion needs at least this score, and a word of the skill's name
/// in the task or two or more matched words. Tuned on the ~85 skills of a
/// real Mac: a lone common word ("explain") stays under it.
const SUGGEST_MIN: f32 = 6.0;

/// One line of a description: its first sentence, kept short.
pub fn one_line(d: &str) -> String {
    let d = d.split_whitespace().collect::<Vec<_>>().join(" ");
    let first = d.split_inclusive(". ").next().unwrap_or(&d).trim();
    crate::truncate(first, 160)
}

// ------------------------------------------------------------------ the cache

static CACHE: Mutex<Option<(PathBuf, Vec<(PathBuf, SystemTime)>, Instant, std::sync::Arc<Index>)>> = Mutex::new(None);

/// What a change to the skill folders changes: each skill folder and its
/// SKILL.md's modified time.
fn fingerprint(home: &Path) -> Vec<(PathBuf, SystemTime)> {
    let mut v = Vec::new();
    for (root, ..) in roots(home) {
        v.push((root.clone(), modified(&root)));
        for d in dirs(&root) {
            let f = d.join("SKILL.md");
            v.push((f.clone(), modified(&f)));
        }
    }
    v
}

/// The index for `home`, rebuilt only when a skill folder changed.
pub fn index_in(home: &Path) -> std::sync::Arc<Index> {
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((h, _, at, idx)) = c.as_ref() {
        // a check costs a few hundred file looks; not more than every 2 s
        if h == home && at.elapsed() < Duration::from_secs(2) {
            return idx.clone();
        }
    }
    let fp = fingerprint(home);
    if let Some((h, old, at, idx)) = c.as_mut() {
        if h == home && *old == fp {
            *at = Instant::now();
            return idx.clone();
        }
    }
    let idx = std::sync::Arc::new(Index::new(scan_in(home)));
    *c = Some((home.to_path_buf(), fp, Instant::now(), idx.clone()));
    idx
}

fn home() -> PathBuf {
    // tests never read the real home: their own folder, or none at all
    #[cfg(test)]
    return TEST_HOME.with(|h| h.borrow().clone()).unwrap_or_else(|| PathBuf::from("/nonexistent-rookery-test-home"));
    #[cfg(not(test))]
    PathBuf::from(std::env::var("HOME").unwrap_or_default())
}

#[cfg(test)]
thread_local! {
    /// Tests point the index at a temporary folder, never the real home.
    pub static TEST_HOME: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

pub fn index() -> std::sync::Arc<Index> {
    index_in(&home())
}

// ------------------------------------------------------------------ for agents

/// The brief's few lines about skills (only for runs with Rookery's tools).
pub fn brief_line() -> String {
    let n = index().entries.len();
    if n == 0 {
        return String::new();
    }
    format!(
        "\nSkills: {n} skills are on this Mac (the person's own, their plugins' and the Library's). They aren't listed here, to keep your turns small; every one is reachable. When a task might fit one, call find_skill with a few words, then use_skill to load the one that fits and follow it. Don't load skills a task doesn't need.\n"
    )
}

/// The line put in front of a job when some skills look like a fit.
pub fn suggestion(task: &str) -> Option<String> {
    let idx = index();
    let s = idx.suggest(task);
    if s.is_empty() {
        return None;
    }
    let names: Vec<&str> = s.iter().map(|e| e.name.as_str()).collect();
    Some(format!("(Rookery: skills made for tasks like this: {}. If one fits, load it with use_skill before you start, and follow it.)", names.join(", ")))
}

/// find_skill: the top five, one line each.
pub fn find_tool(query: &str) -> String {
    let idx = index();
    if query.trim().is_empty() {
        return format!("Give a few words about what you need. There are {} skills.", idx.entries.len());
    }
    let found = idx.find(query, 5);
    if found.is_empty() {
        return format!("No skill matches \u{201c}{}\u{201d}. Go ahead without one, or try other words.", query.trim());
    }
    let mut out = String::from("Best matches (load one with use_skill and its name):\n");
    for e in found {
        out.push_str(&format!("- {} \u{2014} {} ({})\n", e.name, one_line(&e.description), e.source));
    }
    out
}

/// use_skill: the skill's SKILL.md, and where its other files are. Returns
/// the name it found too, for the "Used skill" card.
pub fn use_tool(name: &str) -> Result<(String, String), String> {
    let idx = index();
    let Some(e) = idx.get(name) else {
        let near: Vec<String> = idx.find(name, 3).into_iter().map(|e| e.name.clone()).collect();
        return Err(if near.is_empty() {
            format!("There's no skill called {}. Search with find_skill.", name.trim())
        } else {
            format!("There's no skill called {}. Did you mean: {}?", name.trim(), near.join(", "))
        });
    };
    let text = std::fs::read_to_string(e.dir.join("SKILL.md")).map_err(|_| format!("{}'s SKILL.md can't be read.", e.name))?;
    Ok((
        e.name.clone(),
        format!(
            "Skill {} ({}). Its folder is {}: files it mentions (references, scripts) are there, so read them with your usual tools when the steps call for them.\n\n{}",
            e.name,
            e.source,
            e.dir.display(),
            text
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skill(dir: &Path, name: &str, desc: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("SKILL.md"), format!("---\nname: {name}\ndescription: {desc}\n---\nThe steps for {name}.")).unwrap();
    }

    /// A pretend home with skills of every kind; never the real one.
    pub fn fake_home(tag: &str) -> PathBuf {
        let h = std::env::temp_dir().join(format!("rookery-skillfind-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&h);
        skill(&h.join(".claude/skills/hyperframes"), "hyperframes", "Make, edit, animate or render a video with HyperFrames: promos, explainers, captioned clips, title cards.");
        skill(&h.join(".claude/skills/mug-pricing"), "mug-pricing", "Price print-on-demand mugs from cost, shipping and margin.");
        skill(&h.join(".agents/skills/mug-pricing"), "mug-pricing", "Price print-on-demand mugs from cost, shipping and margin.");
        skill(&h.join(".agents/skills/release-notes"), "release-notes", "Write release notes and a changelog from merged pull requests.");
        skill(&h.join(".claude/plugins/synced/acct/hyperframes/skills/hyperframes"), "hyperframes", "The plugin's copy of a skill you also have.");
        skill(&h.join(".claude/plugins/synced/acct/etsy-clicks-engine/skills/etsy-clicks-engine"), "etsy-clicks-engine", "Etsy shop operating system: listing templates, click-through testing and shop research.");
        skill(&h.join(".claude/plugins/cache/market/pdf-tools/1.0.0/skills/pdf"), "pdf", "Old version.");
        let newer = h.join(".claude/plugins/cache/market/pdf-tools/2.0.0/skills/pdf");
        std::thread::sleep(Duration::from_millis(20));
        skill(&newer, "pdf", "Read, merge, split, fill and create PDF documents.");
        // a Claude app plugin, named by its plugin.json; its copy of a skill
        // that a synced plugin has too is listed once
        let app = h.join("Library/Application Support/Claude/local-agent-mode-sessions/skills-plugin/a/b");
        std::fs::create_dir_all(app.join(".claude-plugin")).unwrap();
        std::fs::write(app.join(".claude-plugin/plugin.json"), r#"{"name":"anthropic-skills"}"#).unwrap();
        skill(&app.join("skills/pptx"), "pptx", "Create, read and edit PowerPoint slide decks (.pptx).");
        let rpm = h.join("Library/Application Support/Claude/local-agent-mode-sessions/x/y/rpm/plugin_01");
        std::fs::create_dir_all(rpm.join(".claude-plugin")).unwrap();
        std::fs::write(rpm.join(".claude-plugin/plugin.json"), r#"{"name":"etsy-clicks-engine"}"#).unwrap();
        skill(&rpm.join("skills/etsy-clicks-engine"), "etsy-clicks-engine", "The app's copy.");
        // dozens of unrelated skills, as on a real Mac, so rare words count
        let topics = ["gardening", "chess", "tax", "recipes", "hiking", "guitar", "astronomy", "knitting", "poetry", "aquarium", "birding", "pottery", "sailing", "yoga", "wine", "coffee", "cycling", "fishing", "origami", "calligraphy"];
        for (n, t) in topics.iter().enumerate() {
            skill(&h.join(format!(".claude/skills/zz-{t}")), &format!("zz-{t}"), &format!("Plan, review and improve {t} projects step by step, with checklists and examples."));
            skill(&h.join(format!(".claude/skills/zy-{t}")), &format!("zy-{t}"), &format!("Answer questions about {t} history and write short guides for beginners ({n})."));
        }
        // marketplace catalogs are not installed plugins: never listed
        skill(&h.join(".claude/plugins/marketplaces/m/plugins/x/skills/catalog-only"), "catalog-only", "Should not appear.");
        h
    }

    #[test]
    fn finds_your_codex_and_plugin_skills_once_each() {
        let h = fake_home("scan");
        let names: Vec<String> = scan_in(&h).into_iter().map(|e| e.name).collect();
        let names: Vec<String> = names.into_iter().filter(|n| !n.starts_with("zz-") && !n.starts_with("zy-")).collect();
        assert_eq!(names, ["hyperframes", "mug-pricing", "release-notes", "etsy-clicks-engine:etsy-clicks-engine", "pdf-tools:pdf", "anthropic-skills:pptx"], "{names:?}");
        let idx = Index::new(scan_in(&h));
        assert!(idx.get("pdf-tools:pdf").unwrap().description.starts_with("Read, merge"), "the newest cached version");
        assert_eq!(idx.get("etsy-clicks-engine").unwrap().source, "plugin etsy-clicks-engine");
    }

    #[test]
    fn suggests_the_skill_a_task_needs_and_nothing_for_plain_questions() {
        let h = fake_home("suggest");
        let idx = Index::new(scan_in(&h));
        let first = |t: &str| idx.suggest(t).first().map(|e| e.name.clone());
        assert_eq!(first("Make a 20 second HyperFrames promo video for our launch").as_deref(), Some("hyperframes"));
        assert_eq!(first("What should I charge for a mug that costs $4 to print and $5 to ship?").as_deref(), Some("mug-pricing"));
        assert_eq!(first("Merge these two PDF documents into one").as_deref(), Some("pdf-tools:pdf"));
        assert_eq!(first("Make a pitch deck as a pptx PowerPoint file").as_deref(), Some("anthropic-skills:pptx"));
        assert_eq!(first("Improve the click-through on my Etsy listing").as_deref(), Some("etsy-clicks-engine:etsy-clicks-engine"));
        for plain in ["In one short sentence: why is the sky blue?", "What is 17 times 23?", "Rename the variable x to count in main.rs", "Reply with exactly the word: alpha"] {
            assert!(idx.suggest(plain).is_empty(), "{plain} -> {:?}", idx.suggest(plain).iter().map(|e| &e.name).collect::<Vec<_>>());
        }
    }

    #[test]
    fn use_skill_returns_the_steps_and_the_folder_and_find_lists_five_at_most() {
        let h = fake_home("use");
        TEST_HOME.with(|t| *t.borrow_mut() = Some(h.clone()));
        let (name, text) = use_tool("impeccable-missing").map(|x| x).unwrap_or_else(|e| ("".into(), e));
        assert!(name.is_empty() && text.contains("no skill called"), "{text}");
        let (name, text) = use_tool("pdf").unwrap();
        assert_eq!(name, "pdf-tools:pdf", "a bare name finds the plugin's skill");
        assert!(text.contains("The steps for pdf") && text.contains("pdf-tools/2.0.0/skills/pdf"), "{text}");
        let found = find_tool("video promo");
        assert!(found.lines().nth(1).unwrap().starts_with("- hyperframes"), "{found}");
        assert!(found.lines().count() <= 6);
        assert!(find_tool("quantum chromodynamics").starts_with("No skill matches"));
        assert!(brief_line().contains("46 skills are on this Mac"));
        TEST_HOME.with(|t| *t.borrow_mut() = None);
    }

    #[test]
    fn the_index_is_rebuilt_when_a_skill_is_added() {
        let h = fake_home("cache");
        assert_eq!(index_in(&h).entries.len(), 46);
        skill(&h.join(".claude/skills/new-one"), "new-one", "A brand new skill about gardening.");
        // the 2-second quick path may still hold the old one; then it must notice
        std::thread::sleep(Duration::from_millis(2_100));
        assert_eq!(index_in(&h).entries.len(), 47);
        assert!(index_in(&h).get("new-one").is_some());
    }
}
