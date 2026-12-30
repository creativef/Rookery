# T00: The project has git, a check command and a CLAUDE.md

Milestone: M0 · Type: build · Depends on: none

## What to build
Run `git init` in the project root and create the branch `work`. Add a `.gitignore` for `app/target/`, `.DS_Store`, `transcript.json`, `feed.json`, `build-activity.log`, `inbox/`, `investigation.cany/`, `pinned/`, `capture/`, `checks/`, `*.log`. Add `scripts/check.sh` to run `cargo fmt --check`, `cargo clippy -- -D warnings` and `cargo test` in `app/`. Fix the 14 current clippy warnings. Write `CLAUDE.md` naming the check command, linking `docs/plan.md`, with the rules below. Then make the first commit.

## Blocks
Git and a work branch; secrets kept out of git; one check command; CLAUDE.md rules

## Done when
- [ ] `git status` is clean after the first commit, and `git ls-files` lists no file under `target/` and no log or transcript file
- [ ] `scripts/check.sh` exits 0 (fmt, clippy with no warnings, 21+ tests)
- [ ] CLAUDE.md has a "Rules every change follows" section: engine code never draws UI; long work never runs on the UI thread; every outside process has a timeout; no tokens or keys in code, logs or state.json; errors show a plain message, never a panic

## How to test
Code tests: the existing 21. App test: `cargo run -- --screenshot out.png` still draws.

## Needs from you
Approve write access to the project folder.
