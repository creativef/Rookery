# Rookery codebase audit

Date: 2026-12-13 · (read-only audit, nothing changed)

## What it is today
A native macOS desktop app in Rust + egui/eframe 0.29 (`app/`), about 9,000 lines across 19 files. It draws a three-pane multi-agent workspace (agents, channels, browser panel, settings, workflows, routines, library); queues, attachments and context compaction have fixed limits.

## Proven by running it
- `cargo test`: **21 of 21 pass** (compiled and run on Linux, 13 Dec 2026). Tests cover compaction, attachment limits, queue draining, routines/workflows, and a save/load round trip.
- `cargo clippy`: 0 errors, 14 style warnings (one unused `mut` in `main.rs:380`, the rest cosmetic).
- Not checked here: the app launching on your Mac. Earlier screenshots in `app/shots/` and `checks/round-*` show all screens drawing.

## The big gap: nothing is real yet
1. **No AI engine is connected.** Every reply comes from `scripted_reply()` in `model.rs:2613`, which invents results such as "41,208 rows checked, 0 orphaned". The nine engines (Sol, Lumen, Verse, Halo, Kite, Lantern, Ember, Local, Custom) are placeholders with fake endpoints like `sol.api`. There is no network code, no process spawning and no threads.
2. **The README contradicts the project goal.** It says Rookery "runs entirely offline" and "no model provider is contacted". The goal is local-first but online: Codex talks to OpenAI, Claude talks to Anthropic.
3. **Permission levels are labels only.** "Inside its folder / ask first / act freely" are stored and shown but enforce nothing. That is harmless while replies are fake and dangerous the moment a real agent can edit files or run commands.

## Risks and bugs, most serious first
| # | Finding | Why it matters | Severity |
|---|---|---|---|
| 1 | Not a git repository | No history, no way to undo a bad change, nowhere safe for real-engine work | high |
| 2 | Settings screen says "Keys are kept in the system keychain" (`settings.rs:22`) but no keychain code exists | A false security claim; the first real key would have nowhere safe to go | high (before any key) |
| 3 | Save writes `state.json` in place (`persist.rs:121`) and load silently drops a file it can't parse (`persist.rs:133`) | A crash mid-write, or one schema change, and the next autosave overwrites all your agents and chats | medium |
| 4 | State folder is still named `openbot` (`~/Library/Application Support/openbot`) | Will collide with the original app's data if it ever uses that folder | low |
| 5 | `model.rs` (2,900 lines) and `shell.rs` (1,700 lines) mix data, rules and drawing | Adding real engines into these files will be slow and fragile; engine code needs its own module | medium |
| 6 | Tick loop runs agent work on the UI thread (`tick_time`, every 0.45 s) | Real engines take seconds to minutes; they must run off the UI thread or the window freezes | high (for the next step) |
| 7 | Channel composer has no attachments; compaction "failed" counter never increments | Known gaps from the earlier status pass | low |
| 8 | Project root holds build leftovers: `target/` (debug build), `transcript.json` (196 KB), `feed.json`, `build-activity.log`, `investigation.cany/`, `.DS_Store` | Must be ignored before the first commit so logs and builds never land in git | low |

## What is good and worth keeping
- Mechanics are tested.
- Attachment paths are never written to disk.
- Persistence exists, autosaves, and has a round-trip test.
- Deterministic `--view` / `--screenshot` flags make screen checks repeatable.
