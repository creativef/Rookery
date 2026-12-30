# Launch: Rookery

## Magic (2026-12-19, UI focus)

Audit only: no app code changed. Pictures in `checks/magic-2026-12-19/`: `walk/` holds the first-run steps, and `onboarding/` holds the empty states at 980 and 1440 (light), plus `empty-states-980-sheet.png`. Everything was drawn from a fresh install (`clean-*` views): no saved data, and nobody's real state.

### Time to magic, today

The named person is David, opening Rookery for the first time. His Mac already has Claude Code signed in, which is the best case. The magic moment is an agent answering something useful, ideally a room of agents working together.

| # | Step | Kind | Picture |
|---|------|------|---------|
| 1 | Read "Connect your providers" (4 provider cards and a "Coming next" list), then Continue | click, read | walk/01 |
| 2 | Read "You're connected" (three tips), then "Make my first agent" | click, read | walk/02 |
| 3 | Type what it should help with | field | walk/03 |
| 4 | Read the builder's choices: name, face, provider, model, thinking, permission level (and the daily limit and folder under "More options") | decision | walk/03 |
| 5 | Create agent | click | |
| 6 | Type the first task in the empty chat | field | |
| 7 | Send | click | |
| 8 | Wait for the answer | wait | |
| 9 | Approve a card, if the run asks first | click | |

**Before: 9 steps and about 3 minutes to the first answer.** Roughly 45 s go on the two dialogs, 60 s on the builder, 20 s on typing and 30–60 s on the run.

- A room of agents working together adds about 8 more steps: Channels, +, name the room, pick members, create, type, send, wait. That makes **about 17 steps and 5 minutes**.
- Without Claude signed in, add the sign-in round trip in the browser: 3 steps and 1–2 minutes.
- These times are estimates, from reading each screen and from earlier real runs. I didn't do a fresh real run, to save quota.

### Biggest friction

1. **Two first-run paths that fight each other.** Behind the welcome dialog, the empty Agents page already offers the best start: three ready-made birds and "Make all three" (walk/04). The dialog hides it and sends you to the full builder instead.
2. **Jargon and decisions too early.** The first screen asks you to think about "providers", "API key", "Keychain", OpenRouter and DeepSeek, and "Coming next: Gemini, Kimi". All of that comes before you've seen anything work. The builder then puts provider, model, thinking and three permission levels in front of a first-time user.
3. **The room, Rookery's unique moment, is the hardest to reach.**
   - Channels' empty state is one small line with no button and no example (`onboarding/empty-channels-*.png`).
   - It says "channel" while the rest of the app says "room".
   - Making a first room takes about 8 more steps.

Also seen:
- **Thin empty pages.** Usage on a fresh install shows "US$0, 0, 0%, 0" tiles, and Schedule shows "0 / 0 / none". These are the thin dashboards PRODUCT.md rejects.
- **Work shows the wrong page.** On a fresh install, Work shows the Agents "roost is empty" page under the Work label.
- **The builder contradicts the welcome.** It says "not signed in" next to Claude in the fresh-install picture, even though the welcome found Claude signed in. Its permission default shows "Inside its folder", while PRODUCT.md says "Ask first" is the default. Both need checking.

### Screenshot test (Lane P)

Nothing in Rookery today is made to be shared:
- An answer is a chat bubble.
- A room is a long scroll.
- Usage is a dashboard.

The most share-worthy things Rookery has are its **bird faces working together**: a room where Quill, Lark and Wren each did their part. No moment packages that.

### Onboarding

- **The good:**
  - The starter flock is already designed and charming.
  - "What a run looks like" shows a real-looking run before you have one.
  - The welcome's Continue button is pinned in sight at 980.
  - Light holds up at 980 and 1440 (`onboarding/agents-light-980.png`, `builder-light-1440.png`). I didn't take dark pictures this round, because the picture views only switch to light.
- **The weak:**
  - The flock is hidden behind the dialog.
  - Tips about right-clicking show up before you have anything to right-click.
  - "Coming next / soon" is a roadmap, not help.
  - Errors (no CLI, not signed in, no key) are clear, but they all live on the first screen, before they matter.
- **How others do it:** comparable agent apps open straight into one prompt box with suggested first asks, and they defer account and model setup until a run needs it. Rookery's own take should open on the *flock* rather than a bare prompt box, because the birds are what nobody else has.

### Daily friction

| Task | Today | Note |
|---|---|---|
| Ask an agent | 3 (click the agent, type, Enter) or 5 by keyboard (Cmd+K, name, Enter, type, Enter) | fine |
| Open a room | 2 (Cmd+2, click) | rooms aren't in the command palette |
| Find a past answer | no bound: open each agent and scroll | Cmd+F only searches agent names and settings; nothing searches messages |
| From a notification | banner, then switch to Rookery, then find the agent | banners are sent through osascript, so clicking one can't open the right chat |
| Dock | the badge shows what's waiting (new today) | |

### Proposed cuts and changes

Size key: S is under half a day, M is about a day, L is several days.

1. **Open on the flock (M).** Merge both welcome steps into one sheet.
   - At the top, an engine line that checks itself: "Claude on this Mac · ready".
   - Below it, the three birds with **"Make all three and start"**.
   - "Make my own" and "Other providers" stay as quiet links.
   - Saves steps 1–5 (about 4 steps and 2 minutes).
2. **First asks, one click (S).** A new agent's empty chat offers 2–3 first questions written for its job, for example Wren's "Find three sources on …". One click sends it. Saves typing the task.
3. **A starter room (M).** "Make all three" also opens **#first-roost** with the three birds and a kickoff chip: "Quill checks my open PRs, Lark drafts the notes, Wren looks up anything unclear". Rookery's unique moment arrives in 2 steps instead of 17.
4. **Providers only when needed (S).**
   - The first screen shows only the engines found on this Mac, in plain words.
   - API keys and "Coming next" move to Settings, and to the moment a run needs them.
   - Removes the jargon from the first minute.
5. **Short builder by default (S).**
   - Only "What should it help with?" and Create.
   - Everything else becomes one summary line ("Rook · Claude · asks before risky steps · change").
   - Fix the "not signed in" mismatch, and set the default to match PRODUCT.md (Ask first).
   - Saves one decision step and most of the reading.
6. **Empty pages that teach by example (M):**
   - Channels: a preview of a room in action, plus "Start a room with my flock".
   - Usage: a faint preview of what fills in after the first run, instead of zeros.
   - Schedule: one-click templates, for example "Every morning: Wren's digest".
   - Workflows: a "Draft → check → approve" template.
   - Work: its own empty state.
7. **The Roost card, share-worthy (M).** "Share as card" on an answer or a finished room makes a picture in the Evening Roost style:
   - the birds' faces in a row on deep slate;
   - the question, and the key lines of the answer;
   - "3 agents · 2 min · $0.04";
   - a small Rookery mark.
   - A "room recap" card ("who did what") when a room finishes. This is the screenshot-test moment.
8. **Search everything (M).** Cmd+F and the command palette find messages across agents and rooms, and the palette lists rooms. Finding a past answer goes from no bound to 2 steps.
9. **Notifications that open the right chat (L).** Use the Mac's own notification system, so clicking a banner opens that agent or room. This needs Rookery packaged as a proper Mac app.
10. **Say "room" everywhere (S).** The Channels page and its empty state say "channel" while the rest of the app says "room".

**After 1–5: 2–3 steps and about 1.5 minutes** to the first useful answer, most of it the run itself:
1. Open the app (Claude found).
2. Click "Make all three and start".
3. Click a first ask, or the room's kickoff, and wait.

This meets the target of under 6 steps and 2 minutes.

**Recommended set:** 1, 2, 3, 4, 5 (the time to magic), 7 (the share moment), and 6 + 10 (no dead screens). 8 next, then 9 later. That makes 1 M-heavy batch of about 5–6 days in all.

Sketch of proposal 1 (one sheet):

```
┌─────────────────────────────────────────────────────────┐
│  ⚓  Welcome to Rookery                                   │
│     Claude on this Mac · ready ●      Codex · sign in    │
│                                                         │
│   [Quill 🦜]        [Lark 🐦]          [Wren 🐤]          │
│   reviews PRs      writes changelog   researches        │
│                                                         │
│   ( Make all three and start )   make my own · other…   │
└─────────────────────────────────────────────────────────┘
```

### After: all ten built (2026-12-19)

**Time to magic, fresh install:** open → **Make all three and start** → click the warm-up in `# first-roost` → wait for the first answer.
That's **2 clicks and a wait** (before: 9 steps, about 3 min). The clicks take about 10 s; the first answer then comes in about as fast as Claude Code answers, so roughly **1 min, estimated**. I didn't time a real model run, to save quota. A first room used to take about 17 steps; now it comes with the flock.

| # | Proposal | What shipped | Proof |
|---|---|---|---|
| 1 | Open on the flock | One welcome sheet: the engines found on this Mac, the three birds, one button | overlap tests (`clean-onboarding`, 140% text, 125–200% zoom); after/01 |
| 2 | First asks | Two written questions per starter bird, two general ones for any other; one click sends; no model call | `a_new_agent_offers_first_questions_that_cost_nothing_to_write`; after/03 |
| 3 | Starter room | The flock goes into `# first-roost` with a one-click warm-up (a hello for any new room) | `make_all_three_and_start_opens_their_first_room`; after/02 |
| 4 | Providers when needed | Keys, other services and "coming next" moved to Settings | after/01 |
| 5 | Short builder | Name, job and one line ("Runs on Claude (ready) and asks you before any change · change"); "checking…" until the CLI answers; **Ask first** by default | `the_builder_says_checking_until_the_cli_answers`; after/04 |
| 6 | Empty pages that teach | Rooms, Usage, Schedule, Workflows and Work show a preview and one way to start (Schedule has two ready-made routines) | overlap tests on the clean pages; after/05 |
| 7 | Roost card | **Share as card** in a room's ⋯ menu, on any room message, and under an agent's latest answer. Saved to Downloads and copied as a picture; paths, links, emails, code and key-like text are blanked | 3 card tests; after/06 |
| 8 | Search everything | Cmd+F (everywhere but Settings) and Cmd+K find words in every chat and room, newest first, and jump to the message; the palette also lists rooms | 2 search tests; after/07 |
| 9 | Notifications open the chat | `app/scripts/make-app.sh` builds `dist/Rookery.app` (id `local.rookery.app`, ad-hoc signed, not notarized). Banners go through Notification Centre, and a click opens the agent's chat, its approval card, or the room. The bare binary still uses osascript | `a_clicked_banner_opens_its_chat_room_or_card`; a click on a real banner is **not tested yet** (needs a person to allow notifications) |
| 10 | "Room" everywhere | Rail, page title, palette, menu bar, settings, workflow steps | full suite |

**Screenshot test:** passes now. The Roost card is the thing to send: a question, three birds, their key lines, and how long it took.

**Left open:**
- The card shows no cost, because Rookery doesn't record cost per room or per answer.
- A banner clicked while Rookery is closed may open the app without jumping to the chat.
- The default for new agents is now **Ask first**, so a first run can show approval cards. To go back, change one line in `creator.rs`.
