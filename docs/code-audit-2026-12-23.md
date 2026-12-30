# Code audit: Rookery, 2026-12-23

Report only. No code was changed for it.

**What this repo does:** Rookery is a Mac app (Rust and egui) where you run a team of AI agents. They are Claude Code and Codex, plus OpenRouter, DeepSeek and custom providers. The agents chat with you, talk in rooms, use a shared board, run routines and night shifts, keep tables, browse the web in their own Chrome, and can undo each other's file changes. Everything is saved in one `state.json` on this Mac. API keys are kept in the Keychain.

**Load I assumed:** one person on one Mac, with 10 to 30 agents and several running at once. Rooms hold thousands of messages, and the app stays open for days. The background helper, the tool bridge, the webhook and the browser pass-through share files with the app.

**How sure each finding is:** I proved 1 and 2 by running a copy of the code (or the same SQLite query) in a scratch folder outside the repo. I checked the others by reading the code. Number 4 is in code I wrote yesterday.

---

## Must fix

### 1. Viewing one big file change can use gigabytes of memory and freeze the app (`app/src/changes.rs:326-332`, `app/src/changes_ui.rs:247,256`)
- **What this is:** After each run, Rookery compares each changed file with its copy from before the run (a "diff"), to show what changed and to allow Undo.
- **Problem:** The diff keeps a full copy of its working row for every step, so its memory grows with the square of the file size. The "too big" guard only kicks in above 20,000 lines in total, and only when the line counts multiplied together pass 50 million, so a 5,000-line file that is fully rewritten still gets diffed. I ran the same function in a scratch copy: that file took **1.6 GB of memory and 0.23 s**. A 10,000-line file would take about 6 GB. It runs on the screen's thread when the run ends. When the file is open in the Changes sheet, it runs again on every frame, twice (`file_diff` is called for the Copy button and again for the view).
- **Fix:** Lower the guard to a size check: when `n + m > 4000`, use the simple "all removed, all added" answer. Then keep the last `file_diff` result in the sheet's state, so it is worked out once and not on every frame. About 6 lines.
- **If we skip it:** An agent that rewrites a lockfile, a CSV or a generated file makes Rookery hang or crash, and opening that diff keeps it stuck.

### 2. One read-only table query from an agent can freeze Rookery for good (`app/src/table.rs:210-245`, called from `app/src/mail.rs:328`)
- **What this is:** Agents can read their tables with `table_query`. The query is checked to be read-only, then run.
- **Problem:** A read-only query can still run forever, for example `WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM c) SELECT max(x) FROM c`. Tool calls are handled on the screen's thread, and nothing stops the query. I ran that query on a scratch database: it was still running at full CPU when I killed it after 4 s. In Rookery the window would stop responding until you force-quit.
- **Fix:** Before running it, start a 3-second timer on a thread that calls `c.get_interrupt_handle().interrupt()`, then return "That query took too long". About 6 lines, with no new dependency.
- **If we skip it:** One careless or tricked agent locks up the whole app, and every other agent's work stops with it.

### 3. Restoring your oldest backup deletes it instead (`app/src/backup.rs:43-52`, `app/src/backup.rs:224-228`)
- **What this is:** Settings › Backups lists up to 14 backups. Restoring one first makes a "before-restore" backup of what is there now.
- **Problem:** Making that "before-restore" copy also trims the list back to the newest 14. When 14 already exist and you pick the oldest, the trim deletes the very file you are restoring. The copy then fails with "No such file", and that backup is gone for good.
- **Fix:** In `install`, copy the chosen file to a temporary file before calling `now(...)`, then put that copy in place. Or call `prune` only after the restore. Two lines moved.
- **If we skip it:** The backup you needed most is lost, at the moment you needed it.

### 4. The "human check" detector fires on normal pages (`app/src/engines/browser.rs:72-96`)
- **What this is:** When an agent's browser lands on a captcha page, the page goes to you instead of the agent (built yesterday).
- **Problem:** It searches the whole page for words like "captcha", "recaptcha", "not a robot" and "press and hold". Many ordinary sign-up, contact and login pages carry the footer "This site is protected by reCAPTCHA…", so they count as a human check. The agent loses that page and you get a card. The second time on that site, the agent is told to stop using it.
- **Fix:** Match only on the page title and the main heading, using the specific phrases ("just a moment", "verify you are human", "are you a robot", "security check"). Drop the bare "captcha", "recaptcha", "hcaptcha" and "press and hold". Add a test with that footer text, checking it is not treated as a human check.
- **If we skip it:** Agents can't finish tasks on many normal sites, and you get cards for pages that need nothing from you.

---

## Should fix

### 5. Two Rookery windows can overwrite each other's work (`app/src/main.rs:116-121`, `app/src/helper.rs:134-143`)
- **What this is:** On start, the app takes a lock file (`app.lock`) so only one writer saves `state.json`.
- **Problem:** When the lock is already held by a live Rookery, `take` returns nothing, and the app starts anyway. It loads and saves every 5 seconds like the first one. For example, the release app and a build from `dist/` are open at once: the last one to save wins, and the other's new messages are lost. Taking the lock is also not atomic: it checks, then writes. The helper checks the app lock before taking its own, so the app can start in between, and the helper then runs routines and saves over the app's work.
- **Fix:** If `take` returns `None`, show "Rookery is already open" and quit. Take the lock with `OpenOptions::new().create_new(true)` instead of check-then-write. The helper should check `app.lock` again after it takes its own lock.
- **If we skip it:** Rare, but when it happens chats and board changes vanish without any error.

### 6. The whole workspace is copied and written every 5 seconds, even when nothing changed (`app/src/main.rs:297-305`, `app/src/persist.rs:133-194`, `app/src/persist.rs:383-394`)
- **What this is:** Autosave.
- **Problem:** Every 5 seconds it clones every agent and room with all their messages, turns that into formatted JSON and writes the file. That's 616 KB today, about 440 MB of writes an hour and about 10 GB a day while the app is open, and it grows with every message. The clone and the JSON work run on the screen's thread, so with thousands of messages the window stutters every 5 seconds.
- **Fix:** Keep a hash of the last JSON written and skip the write when it is the same. Write compact JSON instead of pretty JSON. Later, only save when something has changed. About 8 lines.
- **If we skip it:** Heavy SSD wear, and a stutter that gets worse the longer you use Rookery.

### 7. A failed or stopped fix is reported as "fixed" (`app/src/secondop.rs:222-229`)
- **What this is:** After a second opinion sends work back, the author's fix job is awaited.
- **Problem:** When the fix job errors or is stopped, the state still becomes `Fixed`. The room says "{author} fixed what {reviewer} sent back". In a night shift, the original unchecked answer is posted as "sent back once, then fixed".
- **Fix:** If `out.error` is set, set `State::Failed` with that error as the reason, as the Reviewing branch already does. Three lines.
- **If we skip it:** You trust work as checked and fixed when it wasn't.

### 8. An agent can call the pass-through's private "human check" tool (`app/src/bridge.rs:31`)
- **What this is:** `INTERNAL_TOOLS` lists the calls only the browser pass-through may make, so an agent can't make them through its own tool bridge.
- **Problem:** `browser_human_check`, added yesterday, is not on that list. An agent (or a web page that tricks it) can raise a "hit a human check" card with any address it likes and ask you to deal with it.
- **Fix:** Add `"browser_human_check"` to `INTERNAL_TOOLS`. One word.
- **If we skip it:** A cheap way to send you fake cards that look like they come from Rookery itself.

### 9. Rookery's workspace lives in OpenBot's folder (`app/src/persist.rs:366-372`)
- **What this is:** Everything Rookery saves goes in `~/Library/Application Support/openbot`: `state.json`, `backups/`, `snapshots/`, `shared/`, `tables/` and `browser/`.
- **Problem:** That folder also holds the other app, `/Applications/OpenBot.app` (its `openbot.db`, its logs, Chromium caches and a 1.5 GB `provider-runtimes`). Uninstalling OpenBot with a cleaner app, or by deleting its folder, also deletes Rookery's workspace and all its backups, because the backups are in the same folder.
- **Fix:** Use `~/Library/Application Support/Rookery`. On first start, move Rookery's own files there (the unused `move_profiles` in finding 10 already does this for browser profiles). Leave OpenBot's files where they are.
- **If we skip it:** One routine cleanup of the old app erases everything in Rookery, with no backup left.

### 10. Unused code kept "for later" (`app/src/engines/browser.rs:119-142`, its test at `:715-728`)
- **What this is:** `move_profiles`, marked `#[allow(dead_code)]`, which nothing calls.
- **Problem:** It's about 35 lines, plus a test, that have to be kept working for a move that may never happen.
- **Fix:** Either use it when doing finding 9, or delete it.
- **If we skip it:** Small: code that has to be read and kept up for nothing.

---

## Nice to have

### 11. The webhook serves one caller at a time (`app/src/triggers.rs:105-109`)
- **What this is:** The local webhook (on 127.0.0.1) that starts routines.
- **Problem:** It handles each connection on its listening thread. A caller that sends its headers slowly (each read may wait 5 seconds) holds up every other webhook call until it is done.
- **Fix:** Wrap `serve_one` in `std::thread::spawn`, as the tool bridge already does (`app/src/bridge.rs:327`). One line.
- **If we skip it:** A slow or stuck local script delays your other webhooks.

### 12. A second broken save overwrites the first broken copy (`app/src/persist.rs:417`)
- **What this is:** If `state.json` can't be read, it is renamed to `state.broken.json`, so it is kept.
- **Problem:** If that happens again, the new broken file replaces the earlier one, which may have been the more complete one.
- **Fix:** Add the date and time to the name, like backups do.
- **If we skip it:** Rare, but you lose the copy you would have repaired by hand.

### 13. Undo copies of deleted agents are never cleaned up (`app/src/changes.rs:302-312`)
- **What this is:** Safety copies are trimmed per agent, keeping its newest runs.
- **Problem:** When an agent is deleted, its folder in `snapshots/` stays forever (your folder has `807` and `809`, both empty).
- **Fix:** When an agent is deleted, remove `snapshots/<id>`, or have `prune` remove ids that no longer belong to any agent.
- **If we skip it:** Slow clutter. It could be large if a deleted agent worked on big folders.

I left out 4 smaller ones: style-level notes, and a notification text with a stray backslash.

---

**Verdict:** Fix 1 and 2 first. Each lets one agent run freeze or crash the whole app, and I proved both. Then 3, which loses a backup, and 4, which breaks normal browsing. The saving, lock, bridge-token, path and SQL-writing code is careful and well tested.

**Lean:** -35 lines, -0 dependencies possible. Each dependency earns its place: `rfd` for file pickers, `ttf-parser` for PDF export, `rusqlite` for tables and `image` for icons and pictures.

**Not checked:**
- I read only parts of the screen code: `shell.rs`, `board.rs`, `channels.rs`, `work.rs`, `settings.rs`, `creator.rs` and the other UI files.
- I didn't read these in depth: the Keychain code (`engines/auth.rs`, `engines/keys.rs`), Claude and Codex output parsing, connectors, workflows (`flow.rs`, `workflows.rs`), board talk and Discuss (`talk.rs`, `room.rs`), memory, the menu-bar native code, and the usage and pricing maths (`usage.rs`, `spend.rs`).
- I didn't run a real Keychain test, a load test with thousands of messages, or Rookery with two instances open at once.

---

# Part 2: the parts I skipped (2026-12-23)

Findings 1–13 are fixed (see the Part 1 note). This part is a report only: nothing below is fixed yet.

**What I read in full:**
- the Keychain code (`engines/keys.rs`, `engines/auth.rs`);
- the Claude and Codex output parsers;
- connectors;
- memory's secret checks;
- the night shift and backup models (`nightshift.rs`, `fallback.rs`);
- the spend recording and price maths (`spend.rs`, `catalog.rs`, `cap.rs`);
- the menu-bar native code (`perch.rs`).

**What I ran:**
- Two Rookerys at once in a scratch home, with the real app.
- Every main screen with a heavy workspace: 30 agents with 2,000 messages each, a room with 10,000, and full spend books.
- Four real resumed Claude runs on Haiku in a scratch folder (about 1.6 cents), to check how cost is reported.
- One Codex run whose connection could never get through, so no request reached OpenAI and no quota was used.
- Scratch copies of the password finder.

**How sure each finding is:** I proved 14, 15, 16 and 18 by running them. I checked 17 and 19 by reading the code.

## Must fix

### 14. Two agents can get the same id, and a deleted agent's id comes back (`app/src/model/app.rs:404-406`, `app/src/model/actions.rs:339-342`)
- **What this is:** Every agent has a number (its id). Chats, runs, memory, routines, spend, its browser profile (`browser/<id>`) and its saved browser logins in the Keychain all hang off that number.
- **Problem:** New agents get the id "counter + 500", but Duplicate gives "highest id + 1". These two meet.
  - I proved it: create agent One (id 601), duplicate it (602), create agent Two, and Two also gets 602.
  - Deleting the agent with the highest id, then duplicating any agent, gives the copy the deleted agent's id (proved: deleted 7, the copy got 7).
  - Deleting an agent also leaves its browser profile and its Keychain logins behind, so the copy opens the deleted agent's browser, already signed in, and gets its saved logins.
- **Fix:**
  - Pick every agent id in one place: one larger than both the counter and every id ever used. Keep the counter's value in `state.json`, as it is now.
  - On delete, also remove `browser/<id>` and that agent's logins from the Keychain.
  - Add a test that runs the create → duplicate → create order above.
- **If we skip it:** Two agents share one id, so messages, runs and approvals can land on the wrong one. A copy can be signed in to sites you only gave the deleted agent.

### 15. A short network drop fails a Codex job that would have carried on (`app/src/engines/codex.rs:283-286`, `app/src/engines/mod.rs:101,349`)
- **What this is:** The Codex parser reads `codex exec --json` line by line. A line of type `error` ends the run as failed.
- **Problem:** Codex also prints `error` lines while it retries.
  - I ran it with the connection blocked. It printed `{"type":"error","message":"Reconnecting... 2/5 (stream disconnected…)"}`, then 3/5, 4/5, 5/5, then "Reconnecting... waiting for network", and kept going.
  - Rookery takes the first of those as the end. A Wi-Fi blip of a few seconds marks the job failed, even if Codex gets through a moment later.
  - In a night shift, that task is not retried, because the error isn't a limit.
- **Fix:** Treat a top-level `error` whose message starts with "Reconnecting" as progress, not the end. Only `turn.failed`, or the process ending without a finished turn, should fail the run. Add these lines to the Codex sample test.
- **If we skip it:** Codex jobs fail on a flaky network for no lasting reason, and night shifts lose tasks.

## Should fix

### 16. The Tasks screen gets slow with long chats and several waiting cards (`app/src/work.rs:770-771`, `app/src/work.rs:161-188`)
- **What this is:** Each "Needs you" card on the Tasks board looks itself up.
- **Problem:** That lookup (`needs()`) reads every message of every agent, and it runs once for each card, on every frame.
  - With the heavy workspace, Tasks took 22.8 ms a frame. Every other screen took 0.1 to 0.6 ms: chat 0.61, room 0.49, usage 0.46, library 0.34.
  - A sample showed 86% of the time in that lookup.
- **Fix:** Work out `needs()` once per frame in `work::screen` and pass each card its own entry, or have `need_card` look up the one message by id. A few lines. The measurement is kept as the ignored test `measure_every_screen_with_a_heavy_workspace` in `speed_tests.rs`, to rerun after the fix.
- **If we skip it:** Once you have long chats and a few cards waiting, the Tasks screen stutters while it's open, and scrolling and dragging cards feel heavy.

### 17. A night shift's dollar limit can be passed (`app/src/nightshift.rs:533`, `:630-690`, `:141`)
- **What this is:** You set a total spend for a night shift. When it's reached, the shift pauses.
- **Problem:** There are two gaps:
  - **Tasks run in parallel.** `dispatch` starts every ready task for every free agent in one tick. A task's cost is only known when its run ends. With a $1 limit and three agents each starting a $2 task, the shift spends $6 before it pauses.
  - **Codex and DeepSeek runs carry no price.** Codex reports none, and DeepSeek's model list has no prices. These tasks add $0, so the limit never trips for them. The daily caps (`cap.rs`) already count those agents in tokens; the night shift doesn't.
- **Fix:**
  - Start a new task only while there's room under the limit, counting each running task at its owner's average task cost so far.
  - On the setup form, say that the dollar limit can't see Codex or DeepSeek agents (or limit those in tokens, as the daily cap does).
- **If we skip it:** The limit you typed reads as hard, but a shift can go past it, by a lot with several agents or DeepSeek.

### 18. Some letters can crash the app in memory's password check (`app/src/memory.rs:198-225`)
- **What this is:** Before a fact goes into memory, Rookery checks it for a password ("password: …"). The same check hides passwords in the text sent for memory reviews.
- **Problem:** It finds the spot in a lower-cased copy, then cuts the original text at that spot.
  - Lower-casing changes the length of a few letters, like the Turkish "İ". Then the cut can land in the middle of a letter, and Rust stops the program.
  - I proved it on a scratch copy: `İ password:äbc1234` crashes.
  - Milder cases cut in the wrong place: with `İİ password: pässwörd1`, the first letter of the password is not hidden.
  - The check runs on the app's own thread, so the whole app closes.
- **Fix:** Use `to_ascii_lowercase()`, which never changes positions. The words it looks for are all plain English. One line. Add the two texts above to its test. (`mention.rs` and `palette.rs` already guard against this.)
- **If we skip it:** Rare, but an agent remembering a note with Turkish text, or a room conversation with one, can close Rookery.

## Nice to have

### 19. "Routines while closed" still writes its log in the old folder (`~/Library/LaunchAgents/…`, written by `app/src/helper.rs`)
- **What this is:** If you turned on running routines while Rookery is closed, macOS starts the helper from a small file that names its log path.
- **Problem:** That file was written before the move (finding 9), so its log path still points at `Application Support/openbot/helper.log`. The helper itself now reads and writes Rookery's new folder; only that log goes to the old one.
- **Fix:** When Rookery starts and the setting is on, rewrite the file if its log path isn't in the current folder. Turning the setting off and on does the same by hand.
- **If we skip it:** The helper's log is in the wrong place when you look for it. Nothing else. On your Mac this setting is off today (there is no Rookery file in LaunchAgents), so it only matters if you turn it on with an older build first.

---

**Checked and fine:**
- **Keychain:** tests never touch the real Keychain. "No key" is told apart from "macOS refused". Keys are trimmed and checked before saving, and blanked from the person's own environment for a gateway run.
- **Secrets:** connector secrets go into the server's environment, which another program on the Mac can't read with `ps`. They go on a command line only for Postgres, where the server needs the address there. Arguments that look like keys are refused.
- **Sign-in:** sign-in pages open only `https://` links.
- **Claude's cost:**
  - On a resumed run, `total_cost_usd` is for that turn, not a running total. I checked this with four real runs: 0.35, 0.38, 0.41 and 0.43 cents, each the cost of that turn's tokens.
  - The default OpenRouter model alias (`~anthropic/claude-sonnet-latest`) is on OpenRouter's public price list, so those runs get a price.
- **Two Rookerys at once:** the second one printed "Rookery is already open (process …)" and quit in under a second. The first kept saving and released its lock when it quit.
- **Menu bar:** the status item is made once, its title is set only when it changes, and nothing is freed twice.
- **Night shift:** running jobs are put back after a restart. The order can't loop. Tasks are tried at most twice. Nothing starts after the deadline.

**Verdict (Part 2):** Fix 14 first: two agents sharing an id mixes up their work and can hand a signed-in browser to the wrong agent. Then 15, which fails Codex jobs on a network blip. 16–18 are a few lines each.

**Not checked:**
- I read only the limits and the main loop of board talk and Discuss (`talk.rs`, `room.rs`), and of workflows (`flow.rs`, `workflows.rs`). I didn't read their screens line by line.
- I still haven't read all of `shell.rs`, `board.rs`, `channels.rs`, `settings.rs`, `creator.rs` and `usage.rs`. The heavy-workspace timing covered how fast those screens are, not their logic.
- I didn't run a real Keychain prompt, a real connector server, or a real DeepSeek or OpenRouter run.
