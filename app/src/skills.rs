// Rookery — skills on this Mac.
//
// A skill is a folder with a SKILL.md inside: a short header (name and
// description) and instructions. Claude Code reads them from ~/.claude/skills
// and Codex from ~/.agents/skills, so Rookery lists both and adds new skills to
// the engines you pick. Removing one moves its folder to the Trash.

use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SkillHome {
    Claude,
    Codex,
}

impl SkillHome {
    pub const ALL: [SkillHome; 2] = [SkillHome::Claude, SkillHome::Codex];
    pub fn label(self) -> &'static str {
        match self {
            SkillHome::Claude => "Claude",
            SkillHome::Codex => "Codex",
        }
    }
    pub fn dir_in(self, home: &Path) -> PathBuf {
        match self {
            SkillHome::Claude => home.join(".claude/skills"),
            SkillHome::Codex => home.join(".agents/skills"),
        }
    }
    /// Every folder the engine reads skills from: Codex also reads
    /// $CODEX_HOME/skills (~/.codex/skills), where its own installer puts
    /// them. New skills are still written to `dir_in`.
    pub fn dirs_in(self, home: &Path) -> Vec<PathBuf> {
        match self {
            SkillHome::Claude => vec![self.dir_in(home)],
            SkillHome::Codex => {
                let codex_home = std::env::var("CODEX_HOME").ok().filter(|v| !v.is_empty() && !cfg!(test)).map(PathBuf::from).unwrap_or_else(|| home.join(".codex"));
                vec![self.dir_in(home), codex_home.join("skills")]
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Skill {
    /// The folder name, which is also the skill's id.
    pub slug: String,
    pub name: String,
    pub description: String,
    /// Which engines can see it, and where its folder is for each.
    pub homes: Vec<(SkillHome, PathBuf)>,
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default())
}

/// Read `name:` and `description:` from the `---` header of a SKILL.md.
pub fn read_header(text: &str) -> Option<(String, String)> {
    let text = text.trim_start_matches('\u{feff}');
    let rest = text.strip_prefix("---")?;
    let end = rest.find("\n---")?;
    let head = &rest[..end];
    let mut name = None;
    let mut desc = None;
    let lines: Vec<&str> = head.lines().collect();
    for (i, raw) in lines.iter().enumerate() {
        let line = raw.trim();
        // a folded or literal block (`description: >`): the indented
        // lines under it, joined
        if let Some(v) = line.strip_prefix("description:") {
            if matches!(v.trim(), ">" | "|" | ">-" | "|-" | ">+" | "|+") {
                let body: Vec<&str> = lines[i + 1..].iter().take_while(|l| l.starts_with(' ') || l.starts_with('\t') || l.trim().is_empty()).map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
                desc = Some(body.join(" "));
                continue;
            }
        }
        let val = |l: &str, k: &str| {
            l.strip_prefix(k)
                .map(|v| v.trim().trim_matches('"').trim_matches('\'').trim().to_string())
        };
        if let Some(v) = val(line, "name:") {
            name = Some(v);
        } else if let Some(v) = val(line, "description:") {
            desc = Some(v);
        }
    }
    let desc = desc.filter(|d| !d.is_empty())?;
    Some((name.unwrap_or_default(), desc))
}

/// Every skill in the Claude and Codex folders, one entry per folder name.
pub fn scan_in(home: &Path) -> Vec<Skill> {
    let mut out: Vec<Skill> = Vec::new();
    for (h, root) in SkillHome::ALL.into_iter().flat_map(|h| h.dirs_in(home).into_iter().map(move |d| (h, d))) {
        let Ok(rd) = std::fs::read_dir(root) else { continue };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let slug = e.file_name().to_string_lossy().to_string();
            if slug.starts_with('.') {
                continue;
            }
            let dir = e.path();
            let file = dir.join("SKILL.md");
            let Ok(meta) = std::fs::metadata(&file) else { continue };
            if !meta.is_file() || meta.len() > 256 * 1024 {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&file) else { continue };
            let Some((name, description)) = read_header(&text) else { continue };
            match out.iter_mut().find(|s| s.slug == slug) {
                // the same skill in both of Codex's folders counts once
                Some(s) if s.homes.iter().any(|(x, _)| *x == h) => {}
                Some(s) => s.homes.push((h, dir)),
                None => out.push(Skill {
                    name: if name.is_empty() { slug.clone() } else { name },
                    slug,
                    description,
                    homes: vec![(h, dir)],
                }),
            }
        }
    }
    out.sort_by_key(|s| s.name.to_lowercase());
    out
}

pub fn scan() -> Vec<Skill> {
    // pictures and --try show demo skills, never the ones on this Mac
    if crate::demo_only() {
        return demo();
    }
    scan_in(&home())
}

/// A small made-up shelf of skills for demo data.
pub(crate) fn demo() -> Vec<Skill> {
    let both = |slug: &str| vec![(SkillHome::Claude, PathBuf::from(format!("/demo/.claude/skills/{slug}"))), (SkillHome::Codex, PathBuf::from(format!("/demo/.agents/skills/{slug}")))];
    let claude = |slug: &str| vec![(SkillHome::Claude, PathBuf::from(format!("/demo/.claude/skills/{slug}")))];
    [
        ("changelog", "Changelog", "Turn the week's merged pull requests into a short, plain changelog.", true),
        ("code-review", "Code review", "Review a pull request for bugs, risky changes and missing tests.", true),
        ("mug-pricing", "Mug pricing", "Price print-on-demand mugs from cost, shipping and margin.", false),
        ("release-notes", "Release notes", "Write release notes people outside the team can read.", false),
        ("research-brief", "Research brief", "Find good sources on a question and summarise them with links.", true),
        ("tidy-inbox", "Tidy inbox", "Sort a day's email into reply, read later and done.", false),
    ]
    .into_iter()
    .map(|(slug, name, d, b)| Skill { slug: slug.into(), name: name.into(), description: d.into(), homes: if b { both(slug) } else { claude(slug) } })
    .collect()
}

/// A folder name from a skill name: lower case, words joined by dashes.
pub fn slug_for(name: &str) -> String {
    let mut s = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() {
            s.push(c.to_ascii_lowercase());
        } else if !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
    }
    s.trim_end_matches('-').chars().take(64).collect()
}

/// The text of a new SKILL.md.
pub fn skill_text(slug: &str, description: &str, body: &str) -> String {
    let d = description.trim().replace('\n', " ").replace('"', "'");
    format!("---\nname: {slug}\ndescription: \"{d}\"\n---\n\n{}\n", body.trim())
}

fn check_new(name: &str, description: &str) -> Result<String, String> {
    let slug = slug_for(name);
    if slug.is_empty() {
        return Err("Give the skill a name with at least one letter or number.".into());
    }
    if description.trim().is_empty() {
        return Err("Add a one-line description: it tells the engine when to use the skill.".into());
    }
    if description.trim().chars().count() > 1024 {
        return Err("Keep the description under 1,024 characters.".into());
    }
    Ok(slug)
}

/// Write a new skill into each chosen engine's folder. Refuses to overwrite.
pub fn create_in(home: &Path, name: &str, description: &str, body: &str, homes: &[SkillHome]) -> Result<String, String> {
    let slug = check_new(name, description)?;
    if homes.is_empty() {
        return Err("Pick at least one engine for the skill.".into());
    }
    for h in homes {
        if h.dir_in(home).join(&slug).exists() {
            return Err(format!("{} already has a skill called {slug}.", h.label()));
        }
    }
    let text = skill_text(&slug, description, body);
    for h in homes {
        let dir = h.dir_in(home).join(&slug);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("SKILL.md"), &text).map_err(|e| e.to_string())?;
    }
    Ok(slug)
}

pub fn create(name: &str, description: &str, body: &str, homes: &[SkillHome]) -> Result<String, String> {
    create_in(&home(), name, description, body, homes)
}

fn copy_dir(from: &Path, to: &Path, depth: usize) -> std::io::Result<()> {
    if depth > 8 {
        return Ok(());
    }
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)?.flatten() {
        let ft = e.file_type()?;
        let dest = to.join(e.file_name());
        if ft.is_dir() {
            copy_dir(&e.path(), &dest, depth + 1)?;
        } else if ft.is_file() {
            std::fs::copy(e.path(), dest)?;
        } // links are skipped on purpose
    }
    Ok(())
}

/// Copy a skill folder (or the folder around a picked SKILL.md) into each
/// chosen engine's folder. The folder must hold a SKILL.md with a header.
pub fn import_in(home: &Path, picked: &Path, homes: &[SkillHome]) -> Result<String, String> {
    let src = if picked.is_file() { picked.parent().unwrap_or(picked).to_path_buf() } else { picked.to_path_buf() };
    let text = std::fs::read_to_string(src.join("SKILL.md"))
        .map_err(|_| "That folder has no SKILL.md, so it isn't a skill.".to_string())?;
    let (name, _) = read_header(&text).ok_or("Its SKILL.md has no header with a description.")?;
    let base = src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let slug = slug_for(if name.is_empty() { &base } else { &name });
    if slug.is_empty() {
        return Err("Couldn't make a folder name for that skill.".into());
    }
    if homes.is_empty() {
        return Err("Pick at least one engine for the skill.".into());
    }
    for h in homes {
        let dest = h.dir_in(home).join(&slug);
        if dest.exists() {
            return Err(format!("{} already has a skill called {slug}.", h.label()));
        }
    }
    for h in homes {
        copy_dir(&src, &h.dir_in(home).join(&slug), 0).map_err(|e| e.to_string())?;
    }
    Ok(slug)
}

/// Give a skill one engine has to the other as well: its folder is copied
/// under the same name, so both engines read the same instructions.
pub fn share_in(home: &Path, skill: &Skill, to: SkillHome) -> Result<(), String> {
    let (_, from) = skill.homes.iter().find(|(h, _)| *h != to).ok_or("That engine already has it.")?;
    let dest = to.dir_in(home).join(&skill.slug);
    if dest.exists() {
        return Err(format!("{} already has a skill called {}.", to.label(), skill.slug));
    }
    copy_dir(from, &dest, 0).map_err(|e| format!("Couldn't copy it: {e}"))?;
    if !dest.join("SKILL.md").is_file() {
        let _ = std::fs::remove_dir_all(&dest);
        return Err("Its SKILL.md is a link to somewhere else, so it can't be copied. Import the original folder instead.".into());
    }
    Ok(())
}

pub fn share(skill: &Skill, to: SkillHome) -> Result<(), String> {
    share_in(&home(), skill, to)
}

pub fn import(picked: &Path, homes: &[SkillHome]) -> Result<String, String> {
    import_in(&home(), picked, homes)
}

/// Move a skill's folders to the Trash (~/.Trash), so it can be put back.
pub fn trash_in(home: &Path, skill: &Skill) -> Result<(), String> {
    let trash = home.join(".Trash");
    std::fs::create_dir_all(&trash).map_err(|e| e.to_string())?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    for (h, dir) in &skill.homes {
        // only ever move folders inside the engines' skill folders
        if dir.parent() != Some(h.dir_in(home).as_path()) {
            return Err("That skill isn't in an engine's skills folder.".into());
        }
        let dest = trash.join(format!("{}-{}-{stamp}", skill.slug, h.label().to_lowercase()));
        std::fs::rename(dir, dest).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn trash(skill: &Skill) -> Result<(), String> {
    trash_in(&home(), skill)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rookery-skills-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn header_is_read_with_or_without_quotes() {
        let t = "---\nname: \"Daily Brief\"\ndescription: 'Write a brief.'\n---\n\n# Body";
        assert_eq!(read_header(t), Some(("Daily Brief".into(), "Write a brief.".into())));
        assert_eq!(read_header("# no header"), None);
        assert_eq!(read_header("---\nname: x\n---\nbody"), None, "a description is required");
    }

    #[test]
    fn new_skills_go_to_both_engines_and_are_listed_once() {
        let h = tmp("new");
        let slug = create_in(&h, "Release Notes!", "Write release notes from merged PRs.", "Steps...", &SkillHome::ALL).unwrap();
        assert_eq!(slug, "release-notes");
        assert!(h.join(".claude/skills/release-notes/SKILL.md").is_file());
        assert!(h.join(".agents/skills/release-notes/SKILL.md").is_file());
        let all = scan_in(&h);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].homes.len(), 2);
        assert_eq!(all[0].description, "Write release notes from merged PRs.");
        assert!(create_in(&h, "release notes", "again", "", &[SkillHome::Claude]).is_err(), "no overwrite");
        assert!(create_in(&h, "x", "", "", &[SkillHome::Claude]).is_err(), "needs a description");
    }

    #[test]
    fn a_skill_one_engine_has_can_be_given_to_the_other() {
        let h = tmp("share");
        let dir = h.join(".claude/skills/odd-folder");
        std::fs::create_dir_all(dir.join("refs")).unwrap();
        std::fs::write(dir.join("SKILL.md"), "---\nname: Mug Pricing\ndescription: Price mugs.\n---\nBody").unwrap();
        std::fs::write(dir.join("refs/table.md"), "19").unwrap();
        let s = scan_in(&h).remove(0);
        assert_eq!(s.homes.len(), 1);
        share_in(&h, &s, SkillHome::Codex).unwrap();
        assert!(h.join(".agents/skills/odd-folder/refs/table.md").is_file(), "same folder name, every file");
        let all = scan_in(&h);
        assert_eq!(all.len(), 1, "still one skill");
        assert_eq!(all[0].homes.len(), 2);
        assert!(share_in(&h, &all[0], SkillHome::Codex).is_err(), "no overwrite");
    }

    #[test]
    fn import_copies_the_folder_and_trash_moves_it_away() {
        let h = tmp("imp");
        let src = h.join("Downloads/pdf-tools");
        std::fs::create_dir_all(src.join("scripts")).unwrap();
        std::fs::write(src.join("SKILL.md"), "---\nname: pdf-tools\ndescription: Work with PDFs.\n---\nUse it.").unwrap();
        std::fs::write(src.join("scripts/run.py"), "print(1)").unwrap();
        let slug = import_in(&h, &src.join("SKILL.md"), &[SkillHome::Claude]).unwrap();
        assert_eq!(slug, "pdf-tools");
        assert!(h.join(".claude/skills/pdf-tools/scripts/run.py").is_file());
        assert!(import_in(&h, &h.join("Downloads"), &[SkillHome::Claude]).is_err(), "no SKILL.md, no import");
        let s = scan_in(&h).remove(0);
        trash_in(&h, &s).unwrap();
        assert!(!h.join(".claude/skills/pdf-tools").exists());
        assert!(std::fs::read_dir(h.join(".Trash")).unwrap().count() == 1);
    }

    #[test]
    fn codex_skills_in_its_own_folder_count_and_a_folded_description_is_read() {
        let h = std::env::temp_dir().join(format!("rk-skills-codexhome-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&h);
        let put = |dir: &str, slug: &str, head: &str| {
            let d = h.join(dir).join(slug);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("SKILL.md"), format!("---\nname: {slug}\n{head}\n---\nBody.\n")).unwrap();
        };
        put(".claude/skills", "alpha", "description: Plain one.");
        put(".agents/skills", "alpha", "description: Plain one.");
        put(".codex/skills", "alpha", "description: Plain one.");
        put(".codex/skills", "beta", "description: >\n  Folded over\n  two lines.");
        put(".codex/skills/.system", "builtin", "description: Codex's own.");
        put(".claude/skills", "gamma", "description: |\n  Literal block.");
        let all = scan_in(&h);
        let names: Vec<&str> = all.iter().map(|s| s.slug.as_str()).collect();
        assert_eq!(names, vec!["alpha", "beta", "gamma"]);
        let a = &all[0];
        assert_eq!(a.homes.iter().filter(|(x, _)| *x == SkillHome::Codex).count(), 1, "the same skill in both Codex folders counts once");
        assert_eq!(all[1].description, "Folded over two lines.");
        assert_eq!(all[2].description, "Literal block.");
        let _ = std::fs::remove_dir_all(&h);
    }
}
