# Agent page: work beside the chat

Planned 2026-12-25. **Steps 1 to 3 were built on 2026-12-26** (`app/src/workside.rs`, `changes_ui.rs`, `shell.rs`, `home.rs`). Steps 4 and 5, the live browser and changes while the agent works, are not built. It answers gap 1 in `docs/gap-review-2026-12-25.md`.

## Goal

When an agent has work to show, you see it next to the chat, without opening a sheet or leaving the page. When it has nothing to show, its room and bird fill that side, as today.

## The rule for the right side

The first line that is true decides:

| When | Right side |
|---|---|
| You picked something with the switch | What you picked, until this job ends or you leave the page |
| The agent is using its browser | Browser |
| The current job has changed files | Changes, updating as it works |
| The last job changed files and you haven't closed them | Changes from that job |
| Anything else | The bird in its room |

- "Working, but nothing changed yet" shows the bird. It already acts out what the agent is doing.
- The side changes by itself only when a job starts, first changes a file, first uses the browser, or ends. It never changes while your pointer is over it, you are scrolling it, or you have text selected there. The switch gets a dot instead.
- Closing the work brings the bird back. The Changes card in the chat opens it again.

## Layout

```
 Working                                         Resting
+----------------------+----------------------+  +----------------------+----------------------+
| Home Rooms Work ...  | Changes 4 | Browser x|  | Home Rooms Work ...  |                      |
| (face) Quill    Stop |----------------------|  | (face) Quill   About |                      |
|                      | orders.sql     +2 -2 |  |                      |                      |
| chat                 | migrate.sql    +1    |  | chat                 |     the bird in      |
|                      |----------------------|  |                      |       its room       |
|                      |  3 - total numeric   |  |                      |                      |
| +------------------+ |  3 + total numeric   |  |                      |                      |
| | Needs you: Allow | |      not null ...    |  |                      |                      |
| +------------------+ |                      |  |                      |                      |
| [ Message Quill    ] | Undo this run        |  | [ Message Quill    ] |                      |
+----------------------+----------------------+  +----------------------+----------------------+
```

- **Width.** With work showing, the chat takes 42% and the work 58%. The chat is never under 380 points and the work never under 480. You can drag the line between them, and double-click it to reset. Rookery remembers the width for all agents. With the bird showing, today's sizes stay.
- **Small windows.** If both minimums don't fit, such as large text at 980 wide, the page shows one at a time with a "Chat / Work" switch. A question from the agent puts a dot on Chat.
- **The bird while working.** The 46-point face in the header stays and keeps showing the agent's state. There is no second bird.
- **Questions and approvals.** Open ones sit just above the message box, with the full request in view, and no longer scroll away in the chat. If there are several, the oldest shows with "1 of 3". After an answer, the record stays in the chat.

## What each side shows

**Changes**
- The same files, diff, Copy diff, Restore this file and Undo this run as the sheet today.
- Under 640 points wide, the file list becomes a menu above the diff.
- While the agent works, the heading says "So far" and undo is hidden, because undoing under a running agent would fight with it. Stop comes first.
- If the folder was too big for a safety copy, the side stays with the bird and the chat keeps today's note.
- A small line tells you when the run also made a git commit, since undo doesn't remove it (gap 7).

**Browser**
- The live picture as large as fits, the page title and address, Take control, Show window and Hand back.
- Watching turns on when this side opens and off when it closes, so pictures are only taken while you look.
- Saved logins, Clear sign-ins and Teach a task stay on the Browsers page.

**Not in this version:** a terminal, a file editor, and changes to room pages. Rooms keep the sheet.

## Build steps

Each step leaves Rookery working and can be checked alone.

| Step | What | Main files | Done when |
|---|---|---|---|
| 1 | Pin open questions and approvals above the message box | `shell.rs` | At 980×640 the full request and its buttons are visible without scrolling |
| 2 | Split the page: the rule, the draggable line, the switch, one at a time when small | `home.rs`, `persist.rs`, new `workside.rs` | The rule has a test for every row; the width survives a restart |
| 3 | Changes from finished jobs on the right; one shared view for sheet and side | `changes_ui.rs` | Every action in the sheet works in the side; rooms still use the sheet |
| 4 | Live browser on the right | `browser_ui.rs`, `browsing.rs` | Watching starts and stops with the side; no pictures are taken when it is hidden |
| 5 | Changes while the agent works | `changes.rs` | A changed file appears within 3 seconds |
| 6 | Update `DESIGN.md`, Help, and the test views | docs, tests | See checks below |

Steps 1 to 3 already fix most of the problem. Stop there and use it for a few days if you want a smaller first version.

**Later, on top of this:** comment on a line and send all comments to the agent (gap 3).

## Technical notes

- `home.rs` sets the width in `panel_width` and draws the right side in the `CentralPanel`. The split goes there. `resizable(false)` becomes true only while work is showing.
- The rule is one plain function, `side_for(...) -> Side { Bird, Changes(run), Browser }`, so it can be tested without drawing.
- Live changes need a read-only look at the folder. `changes::finish` can't be reused as it is: it ends the run's record and keeps the "after" copies. Split out the comparing part.
- That comparison walks up to 20,000 files, so it runs on its own thread, after a tool finishes, at most every 3 seconds and never two at once. `PENDING` is per thread today, so the run and folder must be handed over.
- `browser_ui::thumb` opens and shrinks the picture on the drawing thread. With a large live picture that could make the window stutter, so move it to a worker too.
- The 3D room is not drawn while work is showing. That should make these pages cheaper; measure it.
- New saved values need defaults, so an older `state.json` still opens.

## Design rules to change

`DESIGN.md` says the scene is always on the right of an agent's page. New rule: "An agent's page shows its room when there is nothing to look at, and its work when there is." The page still has one filled red button: Send stays quiet, and Undo this run becomes a soft button in the side.

## Checks

- Pictures: resting, changes, live changes, browser, pinned approval and one-at-a-time, in day and evening, at 980×640, 1280×800 and 1470×891, and at 140% text.
- Add those views to the overlap, accessibility and speed tests. Have each test confirm which page it is on, because `changes`, `memory-v2` and `codex-cap` currently show Home (gap 9).
- Keyboard: Tab reaches the switch, the files, the diff and the dragging line, which the arrow keys move. Esc closes the work first, then leaves the agent.
- Calm and Reduce Motion: the side changes with no slide.
- Speed: under 8 ms a frame with a 2,000-message chat beside a 5,000-line diff.
- One real run each with Claude and Codex, in a scratch folder.

## Risks

- **The side changes at a bad moment.** The pointer, scroll and selection rule covers this. It is the first thing to judge in real use.
- **Less of the house.** Working agents are when the bird is most fun. Home and Just watch still show it, and closing the work brings it back.
- **Big folders.** Live changes may lag. If a comparison takes over a second, check less often and say "updated 20 s ago".

## Decided

After a job ends, its changes stay on the right until you close them.

## Changed while building

- One request was already pinned above the message box. The missing part was several at once, and the browser, limit and going-in-circles cards.
- A request too tall to fit above the box stays at the end of the chat, so "Allow once" and the number of recipients are always in view together.
- Files can't be put back while their agent is working, from the card in the chat as well.
