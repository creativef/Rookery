# The house: where every feature lives

David chose "The house" (2026-12-23) and asked for it to be built into Rookery. This file lists every screen, button, menu, shortcut and dialog in Rookery today, and where each one lives in the house. Nothing is dropped. Anything with no good place is listed at the end.

The mockup this follows is "Rookery house screens" (David's private artifact). Its drawing code (birds.js, house.js) is ported to Rust as it is, not redrawn from a description.

## The frame

| Today | In the house |
|---|---|
| Top bar: Rookery mark, status chip ("Session resumed"), + New agent, Aa, status words, bell | Gone as a bar. New agent → Home's button. Aa → Settings > Appearance, plus Cmd +/−. Status words → Home's greeting line ("3 working, 1 needs you"). The bell (notices list) → the Search icon's panel, under "Notices". The chip → a notice on Home. |
| Notes bar under the top bar ("Got it") | Kept, at the top of the text panel on every page. |
| Page rail: Agents, Rooms, Browser, Work, Schedule, Usage, Library, Workflows, Settings | Menu at the top of the text panel: **Home, Rooms, Work, Library**, then Search and Settings icons. Agents → Home (the house, and the list beside it). Browser → an agent's About page (Watch) and Library > Connections (the browsers list). Schedule, Workflows, Usage → Work's tabs (Schedule, Workflows, Costs). |
| Light / dark / Match the Mac / Your own theme; 5 accents | One look, Day and Evening. Settings > Appearance: Match the Mac, By the clock, Day, Evening. Accents and themes are retired with a one-time note; "Your own theme" colours stay saved in state.json, unused. |
| Text size, interface size (Aa, Cmd +/−/0) | Kept in Settings > Appearance; Cmd +/−/0 kept. Body text is 16–17 pt; nothing below 14 pt. |
| Calm motion, Faces that move, Compact rows | Kept in Settings > Appearance. Calm (or the Mac's Reduce Motion) holds the house still. Compact rows: smaller rows in Home's list. |
| The birds window in the menu bar (needs you, working, night shift, Allow once / Deny / Open) | Kept as it is, restyled. |

## Home (was the Agents list)

| Today | In the house |
|---|---|
| Agents list: search, rows (face, name, role, context bar, unread, spinner), + | Home's text panel: greeting, needs-you card first, then one row per agent with its current job. Search → the Search icon (Cmd F). The house on the right shows each agent in its place; click a place to step in. |
| Right-click menu on an agent: Open, New side thread, Pin to top / Unpin, Mark as read / unread, Mute / Unmute notices, Edit agent…, Duplicate, Stop work, Restore, Archive, Delete… | Same menu, on a row and on a place in the house. |
| Archived agents ("Archived · n", restore) | A line at the bottom of Home's list: "Archived · n", which opens them. |
| Delete question (Archive instead, Cancel, Delete for good) | Kept as is (solid card). |
| Cmd 1–9 (jump to page) | Cmd 1 Home, 2 Rooms, 3 Work, 4 Library, 5 Schedule, 6 Workflows, 7 Costs, 8 Settings. |
| Cmd K (palette), Cmd N (new agent), Cmd , (Settings), Cmd F (search), Esc | Kept. |
| Welcome / first run (Make all three and start, look around first), teach | Kept, restyled in the house: the empty house with three rooms waiting. |

## An agent (was the chat + Details panel)

| Today | In the house |
|---|---|
| Header: face, name, handle, state, Resume, Details, … | Its place on the right (the room, the bird at work). Text panel: face, name, role and job, "About" / "Back to chat", Stop or Resume, and the … menu. |
| Chips: engine and model, reasoning, context %, workspace path | About page rows: Thinks with (Change), Reasoning, Context (Summarise now), Works in (Open). |
| Messages, tool calls, code, approvals, questions, files, images, reactions, Read aloud, Share as card, Copy text, Quote in reply, Save this conversation… | Kept in the chat, in the house's type. Approval and question cards are orange: Allow once, For the rest of this run, Decline / Don't allow. |
| Composer: field, attach, mic, files count, Send, steer | Kept. |
| Details tab Session: Engine, Reasoning, Replies, Now, Today (spend, Change limit), Context (Summarise now, automatic), Workspace, Browser switch, Instructions (Edit) | About page, one list: Thinks with, Reasoning, Spent today (limit, Change), Context, Works in, Asks before acting (permission), Browser (On/Off, Watch), Instructions (Edit), Remembers (n facts, Read), Second opinion, Backup models. |
| Details tab Threads (main thread, side threads, Start a side thread) | About page: "Side threads". |
| Details tab Files (transfers, Open the folder) | About page: "Files". |
| Details tab Queue (Run queue, Hold queue, Cancel all, up, down, steer) | About page: "Queue". The current job also shows on Home. |
| Details tab Memory (long-term memory, Review now, Edit, Undo) | About page: "Remembers". |
| Changes (Review changes, Undo this run, Restore…, Copy diff) | Kept on the chat card and its sheet. |
| Edit agent (all creator fields, backups, browser, daily limit, instructions, second opinion) | The same form, reached from About ("Edit everything"), restyled. Its place in the house is set here too. |
| Browser page: list of agents' browsers, Watch live, Take control, Hand back, Stop, Clear sign-ins, give another agent a browser | Watch and Take control open from the agent's About page. The list of all browsers is Library > Connections > Browsers. |

## Rooms (was the Rooms page)

| Today | In the house |
|---|---|
| Rooms list (name, purpose, faces, archived), + new room | The Rooms page: one row per room; the room drawing on the right shows its table. |
| Room: title, Members, Who answers (Everyone in turn / Only the owner / Only the first / Nobody), Files, Night shift, Board, … (Edit room, Share as card, Save conversation, Archive, Restore, Stop the room) | Text panel: title, purpose, Members, and the same menu. The scene: one table, the members around it; the one answering stands with a speech bubble; 2 to 9+ members fit. |
| Messages, @mentions, everyone answers, composer | Kept in the text panel. |
| Board (Ideas, Next, Done, jot, +1, comments, owner, due, Discuss this note, Move to Next, Edit, Remove) | Hangs on the wall above the table: three columns of paper notes. Opens full-size on click; every action is kept. |
| Room files | The room's About ("Files"). |
| New / edit room form | Kept, restyled. |

## Work (was Work, Schedule, Workflows, Usage)

| Today | In the house |
|---|---|
| Work: filters (bird toggles, room, source, Only what needs me), columns Needs you, Ideas, Queued, Working, Done today; drag, reorder, hand over; cards with Open chat, Retry, Allow, Decline, Run once anyway, Raise | Tab "Today". Arched windows, one per agent, are the agent filter. Columns: Needs you, Now, Next (queued), Done today. Board ideas: a "Ideas" line under Next, which opens them. Drag, reorder and hand over kept. Room and source filters kept as two small menus. |
| Schedule: routines (New routine, Edit, Run now, Delete, the routine form, webhooks, folders) | Tab "Schedule". |
| Workflows: list, canvas, steps, links, inspector, runs (keyboard support kept) | Tab "Workflows". |
| Usage: spend by day, provider, agent; plan fees; savings | Tab "Costs" (with today's total in the tab name). |

## Library

| Today | In the house |
|---|---|
| Skills (New skill, refresh, Move to Trash, Save skill, find) | Tab "Skills". |
| Connectors (add a connector, Keychain, remove) | Tab "Connections", with Browsers (from the old Browser page). |
| Templates (teams: save a team, add a team) | Tab "Teams" (templates). |
| Tables | Tab "Tables". |
| Shared room files | Tab "Shared files". |
| Backups (This Mac: Back up now, restore, export, import) | Tab "Backups", and still in Settings > This Mac. |

## Night shift

| Today | In the house |
|---|---|
| Setup (goal, lead, finish by, at most, spend at most, second opinion, Plan it) | The house at evening; the text panel holds the form; "Plan it" pinned below it. |
| Plan review (tasks, Remove, Start the night shift) | Same panel. |
| Running (summary, spent / set aside / left, rows, Pause, Stop, Resume, waiting reasons) | The moon crosses its arc with the shift's real time from start to deadline. Text panel: steps with faces, money bar, Pause, Stop for tonight. |
| Morning report (needs-you first, Plan another night shift) | Same panel, at day. |

## Settings, Search, dialogs

| Today | In the house |
|---|---|
| Settings sections: General, Appearance, Notifications, Providers, Keyboard, This Mac (doctor, data folder, backups, diagnostics), Help | Settings icon; the same sections in the text panel, the house quiet on the right. |
| Palette (Cmd K), search | Search icon: one field that finds agents, rooms, messages, notes, skills and commands. |
| Diagnostics window, Save diagnostics file | Kept (solid card). |
| Clear sign-ins?, delete, restore and overwrite questions, sign-in hand-offs, new-site checks | Kept as solid cards; asks for the person are orange. |
| Share as card | Kept. |
| Notices (bell) | Search panel "Notices", and Home. |

## New: "Just watch"

A button on Home hides the text panel; the house fills the window. An approval still shows as a small orange card in the corner. Esc or the button brings the panel back.

## No good place yet (for David)

- **The Usage page's long tables** (every day, every provider) fit the Costs tab, but they are long. They stay as they are, under Costs.
- **Compact rows** made sense for a long list on the left. With the house, it only shrinks Home's list. Kept, but it may not be worth keeping.
- **Accent colours and "Your own theme"** are retired by the brief. The colours stay saved, so they can come back.
