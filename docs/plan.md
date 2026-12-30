---
status: tasked
app_type: desktop
stack: Rust + egui/eframe 0.29 (macOS first)
---

# Rookery

## What we're building
Rookery is a local-first desktop workspace where several AI coding agents work side by side. Each agent runs a real engine: **Codex** (talks to OpenAI) or **Claude** (talks to Anthropic). Agents, chats, queues and settings stay on this Mac; only the model calls go online.

The UI shell already exists and its mechanics are tested (see `docs/audit.md`). This plan replaces the scripted replies with real engines, safely.

## Who it's for
David, running several agents on his own projects from one window instead of juggling terminals. (Assumed. Confirm in `Memo`.)

## First version
**In:**
- A real **Codex** engine and a real **Claude** engine, each driven through the CLI you already have installed and signed in to (`codex exec --json`, `claude -p --output-format stream-json`). No API keys stored by Rookery in v1.
- Replies stream into the chat as they arrive; the window never freezes.
- Each agent works in one folder you pick.
- The three permission levels are enforced by mapping them onto each CLI's own sandbox/permission modes: inside its folder, ask first, act freely.
- "Ask first" approvals appear as a card in Rookery that you accept or decline.
- Stop works: it kills the run.
- Real token counts feed the existing context gauge.
- **Sign in through the provider's own page.** Each engine card has a Sign in button. Rookery runs the CLI's login command (`codex login`, `claude auth login`), which opens OpenAI's or Anthropic's sign-in page in your browser, where you can also create an account. The token stays in the CLI's own store (macOS Keychain, or `~/.codex`). Rookery never sees or saves it.
- Sign-in status per engine (`codex login status`, `claude auth status`), refreshed on start and after a login, plus a Sign out button. A fallback shows the login link or device code when the browser doesn't open.
- Clear errors when a CLI is missing or signed out. A missing CLI shows its install command; Rookery doesn't install it for you.
- Safe saving (write to a temp file, then rename; keep a backup instead of discarding an unreadable file).
- Honest copy: README and Settings stop claiming "offline" and "keychain".

**Not yet:**
- The seven made-up engines (Sol, Lumen, Verse, Halo, Kite, Lantern, Ember). Hidden, not deleted.
- Grok, local model servers, custom OpenAI-compatible endpoints.
- MCP marketplace, team accounts, voice, remote sessions.

## What people can do
1. **Agents list:** create an agent, choose Codex or Claude, pick its folder and permission level.
2. **Conversation:** send a task, watch the reply stream in, see tool calls and file edits as they happen, stop a run, queue more messages (existing 20-message queue).
3. **Approval card:** in "ask first" mode, accept or decline a command or edit before it runs.
4. **Settings → Engines:** one card per provider showing installed / signed in / which account, with Sign in and Sign out buttons that open the provider's own sign-in page.
5. **First run:** if no engine is signed in, Rookery opens on the Engines screen so the first thing you do is sign in.

First milestone delivers the magic moment: one real Claude or Codex agent answering in Rookery, streaming, in its own folder.

## What the app remembers
Already in `state.json`: agents, channels, messages, queues, routines, workflows, settings. New: each agent's engine (Codex/Claude), its folder path, and the engine's session id so a conversation can resume. No keys, no attachment paths.

## Stack
Keep Rust + egui. Engines run as child processes on a background thread each, sending events to the UI over a channel (`std::sync::mpsc`), so no async runtime is needed.
Code organisation: a new `engines/` module (`mod.rs` trait + `codex.rs` + `claude.rs`) that knows nothing about drawing; `model.rs` only consumes engine events; UI files only draw.

## Blocks this app needs
| Block | Why this app needs it | Stage |
|---|---|---|
| Git and a work branch | No history exists today | now (T00) |
| Secrets kept out of code and git | Logs and transcripts sit in the root | now (T00) |
| One check command (`cargo fmt --check && cargo clippy -D warnings && cargo test`) | Gate for every task | now (T00) |
| Background work off the UI thread | Real runs take minutes | now |
| Timeouts and cancel | A hung CLI must not hang Rookery | now |
| Structured output parsing | Both CLIs emit JSON lines; parse, don't scrape | now |
| Autonomy guardrails | Agents edit files and run commands | now |
| Prompt-injection awareness | Agents read files they didn't write; "ask first" is the defence | now |
| Error handling with clear messages | Missing CLI, signed out, rate limited | now |
| Safe file writes | Avoid losing all state on a crash | now |
| Budget visibility | Real calls cost money; show tokens per run | now |
| Sign-in via provider OAuth (owned by each CLI) | You sign in on the provider's page; no passwords or tokens in Rookery | now |
| Tests with a fake CLI | Engine logic tested without spending money | now |

**Before going live:** signed and notarised macOS build, crash log, an update path, privacy note on what leaves the Mac.
**Later, when the app has users:** direct API-key mode with keychain, more engines, channels with real engines, tracing.

## Technical decisions
- Drive the installed CLIs, not the raw APIs: they bring sign-in, tool use and sandboxing for free (chosen by the user, 2026-12-13).
- Threads + `mpsc` instead of tokio: fewer moving parts (left to Claude).
- An engine is an adapter: install check, sign-in command, status command, run command, event parser. Adding "any provider" later means adding one adapter for a provider whose CLI has a browser sign-in (chosen by the user: sign in on the provider's page, 2026-12-13).
- Hide placeholder engines behind a flag rather than delete them (left to Claude).

## Things only you can do
- Confirm `codex` and `claude` are installed and signed in on this Mac.
- Set spending limits in your OpenAI and Anthropic dashboards if you use API billing.
- Approve write access to the project folder so Rookery can get git and `docs/`.

## How we'll know it works
- Code tests for the event parsers using recorded JSON-line samples from each CLI.
- A fake `codex`/`claude` script on `PATH` in tests to check streaming, stop, timeout, missing CLI and bad output without real calls.
- One manual real run per engine at each milestone.
- A behavior table in `Harden`, with 100% bars on permission enforcement.

## Milestones (draft, detailed in `Tasks`)
- **M0 Safety net:** git, `.gitignore`, check command, `CLAUDE.md`, fix clippy warnings, safe save.
- **M1 Prove it (PoC):** one Claude agent streams a real reply into Rookery in its folder. Time box: 1 day.
- **M2 Both engines and sign-in:** Engines screen with Sign in/Sign out through each provider's page, Codex added, stop, timeout, errors, token counts, session resume.
- **M3 Permissions:** three levels enforced, approval cards, tests that "inside its folder" can't write outside.
- **M4 Honest app:** README/Settings copy, placeholder engines hidden, Engines status screen.

## Changed since the last challenge
- 2026-12-15: rooms with real engines and real browsing are built (T23, T26, T28-T30), so they're no longer under "Not yet"; so are API keys kept in the Keychain (OpenRouter, DeepSeek; engines/keys.rs). T00 skipped: no git, David's choice.
- First draft, written from the codebase audit.
- Engines run through the installed CLIs (user's choice).
- Sign-in happens on each provider's own page, launched from Rookery (user's request).

## Challenge notes
- Challenge pass skipped for now (Lane S assumed). Tasks written 2026-12-13: 21 tasks over M0 to M4, see docs/tasks/index.md.

## Open questions
None. Assumed: Lane S (Rookery is for David), with permission and secret behaviors held to 100% anyway. Grok stays in Not yet.
