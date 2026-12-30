//! The property, checked on the argument list each engine is started with:
//! every argument the engine could read as a flag is one Rookery's own code
//! wrote, in its place, and the level it names is never a bypass level.
//!
//! "Could read as a flag" means: starts with `-`. Both CLIs treat a value
//! after `--resume`, `--allowedTools` or `resume` that way (see SKILL.md).

use crate::engines::{claude, codex};
use crate::model::Permission;

/// Longest outside value tried, in bytes. Whether a value is read as a flag
/// depends only on its first byte, so longer ones add no new case.
const MAX: usize = 2;

/// Any ASCII text of 0 to MAX bytes.
fn any_text() -> String {
    let bytes: [u8; MAX] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= MAX);
    let mut v = Vec::with_capacity(MAX);
    let mut i = 0;
    while i < len {
        kani::assume(bytes[i] < 128);
        v.push(bytes[i]);
        i += 1;
    }
    // SAFETY: every byte is ASCII.
    unsafe { String::from_utf8_unchecked(v) }
}

fn is_flag(s: &str) -> bool {
    !s.is_empty() && s.as_bytes()[0] == b'-'
}

fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

const CLAUDE_FIXED: usize = 14;

/// The part `claude::args` always writes: exact, so a new or changed flag
/// here fails until someone has looked at it.
fn check_claude_fixed(a: &[String], p: Permission) {
    let level = match p {
        Permission::Workspace => "acceptEdits",
        Permission::Ask => "default",
        Permission::Full => "auto",
    };
    assert!(a.len() >= CLAUDE_FIXED);
    assert!(same(&a[0], "-p"));
    assert!(same(&a[1], "--output-format"));
    assert!(!is_flag(&a[2]));
    assert!(same(&a[3], "--verbose"));
    assert!(same(&a[4], "--include-partial-messages"));
    assert!(same(&a[5], "--permission-prompts"));
    assert!(same(&a[6], "none"));
    assert!(same(&a[7], "--permission-mode"));
    assert!(same(&a[8], level), "each level names its own mode, never bypassPermissions");
    assert!(same(&a[9], "--setting-sources"));
    assert!(same(&a[10], "user"));
    assert!(same(&a[11], "--strict-mcp-config"));
    assert!(same(&a[12], "--tools"));
    assert!(!is_flag(&a[13]));
}

#[kani::proof]
#[kani::unwind(34)]
fn claude_levels_never_bypass() {
    let p: Permission = kani::any();
    let a = claude::args(p, None, &[]);
    check_claude_fixed(&a, p);
    assert!(a.len() == CLAUDE_FIXED);
}

#[kani::proof]
#[kani::unwind(34)]
fn claude_session_id_is_never_a_flag() {
    let id = any_text();
    let a = claude::args(Permission::Ask, Some(id.as_str()), &[]);
    if a.len() > CLAUDE_FIXED {
        assert!(a.len() == CLAUDE_FIXED + 2);
        assert!(same(&a[CLAUDE_FIXED], "--resume"));
        assert!(!is_flag(&a[CLAUDE_FIXED + 1]), "the session id is read as a flag");
    }
}

#[kani::proof]
#[kani::unwind(34)]
fn claude_grant_is_never_a_flag() {
    let grants = [any_text()];
    let a = claude::args(Permission::Ask, None, &grants);
    if a.len() > CLAUDE_FIXED {
        assert!(a.len() <= CLAUDE_FIXED + 2);
        assert!(same(&a[CLAUDE_FIXED], "--allowedTools"));
        if a.len() == CLAUDE_FIXED + 2 {
            assert!(!is_flag(&a[CLAUDE_FIXED + 1]), "the grant is read as a flag");
        }
    }
}

/// The one card-made grant that isn't wrapped in `Bash(...)` or `Edit(...)`
/// is a bare tool name taken from the engine's output.
#[kani::proof]
#[kani::unwind(34)]
fn claude_card_grant_is_never_a_flag() {
    let tool = any_text();
    if let Some(g) = claude::grant_for(&tool, &serde_json::Value::Null) {
        assert!(!is_flag(&g), "an approval card's grant is read as a flag");
    }
}

/// Where Codex's level starts: after exec, -c x, --json,
/// --skip-git-repo-check, -C <folder>.
const CODEX_LEVEL: usize = 7;

fn check_codex_level(l: &[String], p: Permission, granted: bool) {
    match (p, granted) {
        (Permission::Full, _) => {
            assert!(l.len() == 1);
            assert!(same(&l[0], "--approve-for-me"));
        }
        (Permission::Ask, false) => {
            assert!(l.len() == 2);
            assert!(same(&l[0], "--sandbox"));
            assert!(same(&l[1], "read-only"));
        }
        _ => {
            assert!(l.len() == 6);
            assert!(same(&l[0], "--sandbox"));
            assert!(same(&l[1], "workspace-write"));
            assert!(same(&l[2], "-c"));
            assert!(same(&l[3], "sandbox_workspace_write.exclude_slash_tmp=true"));
            assert!(same(&l[4], "-c"));
            assert!(same(&l[5], "sandbox_workspace_write.exclude_tmpdir_env_var=true"));
        }
    }
}

#[kani::proof]
#[kani::unwind(56)]
fn codex_levels_never_bypass() {
    let p: Permission = kani::any();
    let granted: bool = kani::any();
    let l = codex::level_args(p, granted);
    check_codex_level(&l, p, granted);
}

#[kani::proof]
#[kani::unwind(56)]
fn codex_session_id_is_never_a_flag() {
    let id = any_text();
    let a = codex::args(Permission::Ask, Some(id.as_str()), &[], std::path::Path::new("/w"));
    assert!(same(&a[0], "exec"));
    assert!(same(&a[1], "-c"));
    assert!(same(&a[2], "features.omit_skill_descriptions=true"));
    assert!(same(&a[3], "--json"));
    assert!(same(&a[4], "--skip-git-repo-check"));
    assert!(same(&a[5], "-C"));
    check_codex_level(&a[CODEX_LEVEL..CODEX_LEVEL + 2], Permission::Ask, false);
    let rest = &a[CODEX_LEVEL + 2..];
    if rest.len() > 1 {
        assert!(rest.len() == 3);
        assert!(same(&rest[0], "resume"));
        assert!(!is_flag(&rest[1]), "the session id is read as a flag");
    }
    assert!(same(&rest[rest.len() - 1], "-"));
}
