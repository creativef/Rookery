# Rookery gap review, 2026-12-25

Review only. No app code was changed.

Method: DEGRADED, single context. One reviewer did both the design review and the scan, where Impeccable asks for two separate ones. The scan (`impeccable detect`) returned no findings, but it reads web markup and Rookery is Rust, so that says nothing about quality.

Evidence: about 60 pictures of the current build in demo mode (`checks/review-2026-12-25/`), the code, four similar apps' public request lists, Claude Code's docs, and vendor comparison pages. No real agent runs. VoiceOver was not tested. Assumed: Rookery is for David only.

## Ranked gaps

Size: S is under a day of agent work, M is a few days, L is longer. These are rough guesses.

| # | Gap | Kind | Size | Decision |
|---|---|---|---|---|
| 1 | An agent's page gives half the window to a picture | UX | M | Fix |
| 2 | Two agents can't work on the same project at once | Feature | L | Build |
| 3 | You can read a change but not answer it | Feature | M | Build |
| 4 | A job that hits a plan limit fails instead of waiting | Feature | S | Build |
| 5 | Text boxes don't look like text boxes | UX | S | Fix |
| 6 | Red means too many things | UX | S | Fix |
| 7 | Undo doesn't cover git, and doesn't say so | Safety | S | Fix |
| 8 | Workflow steps are hidden under the side panel | UX | S | Fix |
| 9 | Three test pictures show Home, not the screen they name | Quality | S | Fix |
| 10 | Library holds unrelated things, three tab rows deep | UX | M | Fix |
| 11 | New agent asks about the hat before the permission | UX | S | Fix |
| 12 | No way to answer from a phone | Feature | L | Later |
| 13 | No signed app or updates | Release | M | Only if others will use it |

### 1. An agent's page gives half the window to a picture [P1]
- Seen: `agent.png`, `agent-1920.png`. The chat stops at 700 points and can't be resized (`home.rs` `panel_width`, `resizable(false)`). On a 1470-point screen the bird gets 52%.
- Effect: in the demo chat the top of an approval card is scrolled out of view, so you see "Allow once" without the words above it. Changes opens as a sheet over the chat, and the browser lives in Library.
- Fix: keep the bird while the agent rests. When there is work to show, use that half for changes, files or the live browser. Let the divider move.

### 2. Two agents can't work on the same project at once [feature]
- Code: `turns.rs` makes jobs in the same folder wait in line, up to 20 minutes. That is safe, but it removes the main benefit of several agents on one project. There is no use of git anywhere in the app code.
- Others: Conductor, Orca, Claude Code Desktop, Codex and Nimbalyst all isolate parallel work; most use git worktrees.
- Fit: Rookery already makes near-free copies of a folder before each run (`changes.rs`, APFS clones). The same copies could hold parallel work, with a "bring the changes back" step. That needs no git. Orca users also ask for less forced worktree use (issues 13846, 2654 and 20599).

### 3. You can read a change but not answer it [feature]
- Code: the changes sheet offers Copy diff, Restore this file and Undo this run. To ask for a fix you go back to the chat and describe the line in words.
- Others: Claude Code Desktop lets you comment on a line and the agent answers with a new diff.
- Build: click a line, write a note, send all notes as one message.

### 4. A job that hits a plan limit fails instead of waiting [feature]
- Code: night shift reads the reset time and waits (`nightshift.rs` `reset_at`). An ordinary job moves to a backup model if you set one. If not, it fails and you press Retry.
- Others: "Auto resume after limit reset" has 93 votes on Codex (issue 28931).
- Build: reuse `reset_at` for ordinary jobs, shown as "Waits until 15:00".
- **Built 2026-12-26** (`limits.rs`). Night shift keeps its own waiting. Not tested against a real limit.

### 5. Text boxes don't look like text boxes [P1]
- Seen: `routine-mail.png`, `workflows-edit.png`, `settings.png`, `agent.png`. Many fields have no edge. Hint text is the same dark ink as typed text, because the theme overrides all text colour (`theme.rs:559`). "Search settings" reads as a tab. In the routine form, choices are plain words with a small dot by the chosen one.
- The New agent form already has the right style: a visible edge and fill.
- Fix: use that field style everywhere, and paler hint text at 4.5:1 or better.

### 6. Red means too many things [P2]
- Seen: red is the main button, every link, a switch that is on, "running", "failed", "Overdue", "Remove" and progress bars (`general.png`, `workflows-loop.png`, `work.png`).
- `DESIGN.md` reserves it for "go". A red switch reads as off or wrong, and "running" looks the same as "failed".
- Fix: green or ink for on and running, ink with an underline for links, red for the main button. Give failures an icon as well as a colour.

### 7. Undo doesn't cover git, and doesn't say so [P2]
- Code: `.git` is on the safety copy's skip list. If an agent commits, "Undo this run" restores the files and leaves the commit. The sheet says "Undo puts every file back as it was before this run."
- Not tested with a real commit; read in code.
- Fix: when the repository's latest commit changed during the run, say so on the card.

### 8. Workflow steps are hidden under the side panel [P2]
- Seen: `workflows-edit.png` cuts three of six steps at 1280 wide. At 980 (`workflows-edit-980.png`) the panel's own text runs off the window.
- Fix: fit the steps to the free space when the panel opens, and wrap the panel text.

### 9. Three test pictures show Home, not the screen they name [P2]
- `changes`, `memory-v2` and `codex-cap` open Home since the house redesign, because `apply_view` doesn't step into the agent's page for those names.
- The overlap test lists `changes` and the accessibility test lists `memory-v2`, so those tests may be passing on the wrong screen.
- Fix: step into the agent for these views, and have the test check the page it landed on.

### 10. Library holds unrelated things, three tab rows deep [P2]
- Skills, Pages, Brand voice, Files & tables, Add-ons and Backups share one menu. Live browsers are under Library, Add-ons, Browsers.
- Fix: move the browser to the agent's page (see 1), Backups to Settings under This Mac, and Pages beside Work.

### 11. New agent asks about the hat before the permission [P2]
- Seen: `new.png`. Name, job, bird, colour and clothing fill the first screen. What it may do and its folder come after a scroll, and the folder is inside "More".
- Fix: put one line under the job: "Runs on Claude, in ~/work/rook, asks first. Change". Fold the look into one row.

### 12. No way to answer from a phone [feature]
- Conductor, Orca, Nimbalyst, Claude and Codex all have some phone access. Rookery's approvals wait until you are back at the Mac.
- It conflicts with local-first unless it is only a push that says "Quill needs you". Decide this after 1 to 5.

### 13. No signed app or updates [release]
- Task T66 is still open. It matters only if someone else installs Rookery.

## Skip
- A built-in code editor and language server support. They are Orca's top requests, but they would turn Rookery into another code editor.
- More engines. OpenRouter, DeepSeek and custom providers are in already.
- Several Claude accounts. It is the top desktop request on Claude Code (1,268 votes), but only useful if you have more than one. Tell me if you do.
- More animals, clothes or scenes. The house is already the most distinctive part.

## Small fixes
- "Costs, US$1.90 today" is a tab whose name keeps changing. Keep "Costs" and put the figure on the page.
- Help says "How do i".
- The main button on the Teach review sheet is cut in half by the fold at 1280×800 (`teach-review.png`).
- An API error in a chat still offers Read aloud and Share as card (`david-chat.png`). `explain()` passes unknown errors through as raw text.
- Home, onboarding, rooms and night shift mix flat and 3D drawing.
- Watching a browser live leaves a large gap and wraps "0 saved logins" (`browser-watch.png`).

## Design score: 29/40

| # | Heuristic | Score | Why |
|---|---|---|---|
| 1 | Visibility of system status | 4 | Working, waiting and needs-you are clear everywhere |
| 2 | Match with the real world | 3 | Plain words; some tokens such as `{{previous}}` leak through |
| 3 | User control and freedom | 3 | Stop, undo and versions; fixed layout; git not covered |
| 4 | Consistency and standards | 2 | Several field and button styles; red overloaded |
| 5 | Error prevention | 3 | Ask first and exact mail previews; permission is below the fold |
| 6 | Recognition over recall | 2 | Hidden fields; browser three levels down |
| 7 | Flexibility and efficiency | 3 | Search everything, shortcuts; no line comments |
| 8 | Aesthetic and minimalist design | 3 | Lovely Home; the picture crowds the work on an agent's page |
| 9 | Error recovery | 3 | Going-in-circles card is excellent; raw errors remain |
| 10 | Help and documentation | 3 | Good short help and empty pages |

The 12-20 critique gave 35/40, but to the old look. This is the first critique of the house, so the two are not a like-for-like drop.

Specific to this product: yes. No other app in this group looks like this, and the scene shows real state.

Working well: Home answers "does anyone need me?" in a second. The mail approval shows exactly what will be sent. The going-in-circles card says what happened and gives three choices.

Cognitive load: 3 of 8 checks fail (choices per screen, hierarchy on the agent's page, progressive disclosure in New agent). That is moderate.

People: a power user is slowed by the fixed chat width and by leaving the diff to comment. A first-time user will not see where to type in the routine form, or what the agent may do before pressing Move in.

## Proven, better, new

```
PROVEN-BETTER-NEW CARD — Rookery
Instinct   : People who hand work to several helpers want to see at a glance who is busy, who is stuck and who needs them.   [durable — keep]
Primary    : Conductor — audience match: Mac users running Claude Code and Codex side by side on their own projects.

Proven — think about:
  - Isolation per task (Conductor, Orca, Claude, Codex). Rookery queues instead. Is waiting acceptable for how you work?
  - Line comments that go back to the agent (Claude, Conductor). Rookery stops at viewing.
  - Phone access (all five). Rookery has none by choice of local-first. Is a push alone enough?
  - Plan usage in view (Conductor, Orca, Nimbalyst). Rookery shows costs and tokens, not what is left of the plan.

Better — think about:
  - Whole-run undo on any folder, no git needed. Would git users still trust it, given it skips commits?
  - Going-in-circles pause with a reason. Which rivals have it was not checked.
  - Copies without git as parallel workspaces (adjacent variant; Orca users ask for no-worktree sessions).
  - Night shift with a money limit. Test: does it finish something useful on three real nights?

New — think about:
  - The house. About half the agent page, so load-bearing there; harmless on Home.
  - Pages, brand voice, tables and mail drafts. This serves shop work, not coding. Which one is Rookery for?
  - Rooms where agents talk in turn. Test: count last month's room results you used.
  - Teaching a task by showing. Test: did a taught skill run twice without help?

Graveyard  : Conductor announced it is joining Meta (Nov 4, 2026). Sources disagree on whether the wind-down was reversed.
Anti-signal: none claimed.
Sharpest tensions: coding tool or small-business helper; picture or work on the agent page; queue or parallel.
```

## Sources and limits
- Requests: public GitHub issue lists for [Orca](https://github.com/stablyai/orca/issues), [Parallel Code](https://github.com/johannesjo/parallel-code/issues), [Claude Code](https://github.com/anthropics/claude-code/issues) and [Codex](https://github.com/openai/codex/issues), read 2026-12-25.
- Features: [Claude Code Desktop docs](https://code.claude.com/docs/en/desktop), [Conductor docs](https://www.conductor.build/docs/), and rival vendors' comparisons from [Caprock](https://caprock.dev/guides/coding-agent-desktop-apps/), [Traycer](https://traycer.ai/compare/best-parallel-coding-agent-tools) and [Nimbalyst](https://nimbalyst.com/blog/best-multi-agent-desktop-apps-claude-code-codex-2026/). Treat vendor pages as biased.
- Conductor's future: [its changelog](https://conductor.build/changelog), [Developers Digest](https://www.developersdigest.tech/blog/conductor-joins-meta-shutdown-timeline-alternatives-2026).
- Reddit blocked the research tool, X was not connected, and YouTube returned nothing recent. So user demand here rests on GitHub votes, which lean towards programmers.
