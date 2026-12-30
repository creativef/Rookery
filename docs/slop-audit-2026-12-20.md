# Slop audit: Rookery, 2026-12-20

How this was done:
- Fresh pictures of 12 screens at 1300×860, in light and dark: `checks/slop-2026-12-20/screens/`.
- Checked against antislop's Part 1 (slop patterns) and Part 3 (Liveliness Toolkit), read from its rulebook and not installed, plus Impeccable's critique questions.
- antislop is written for web pages, so only the parts that fit a native Mac app were used. Its CSS, mobile, landing-page, pricing and testimonial rules don't apply here.
- Crops of each finding are in `checks/slop-2026-12-20/`.

Reading it as: a working tool for one person watching many agents, in a warm, quiet "evening roost" language. **Dials today: ENERGY 1 / RHYTHM 1 / MOTION 1**, but reached by sameness, not by choice. Every screen is built from the same three parts: a panel, a card and a pill.

## Findings, worst first

### 1. Boxes in boxes (antislop "Nested Boxes")
The window holds three rounded panels. Each panel holds rounded cards, each card holds a tinted icon tile and rounded pills, and some pills hold a dot. A room row in the Rooms list is four containers deep, carrying one name and one line. The eye meets an outline at every step and never lands.
Pictures: `01-boxes-in-boxes.png`, `04-board-cards-and-chips.png`.

### 2. Pills on everything (antislop "Excessive Border Radius", "AI Capsule Badges")
All of these use the same capsule:
- members, the model, reasoning, context and status;
- the Members / Who answers / Files / Board buttons;
- the board columns, Ideas / Next / Done, and Add;
- the file chips and the room's "Everyone answers".

Things you can click and things that are only facts look identical, so nothing tells you which is which. The agent header alone carries five capsules in one row.
Pictures: `02-pills-everywhere.png`, `10-header-chip-row.png`.

### 3. One accent, on every action, in two colours (antislop "Excessive Accent Color")
Amber/orange sits on:
- Add, Board, Details and Read all;
- the You avatar and @mentions;
- the tab marker and the Work column frames;
- the Start, Make and Allow buttons.

Coral marks Stop, Decline and errors, and green marks "Everyone answers" and status. With amber everywhere, the one thing that needs you (an Ask-first card) doesn't stand out more than a "Read all" link.
Picture: `09-accent-on-every-action.png`.

### 4. The sparkle does four jobs (antislop "Generic AI Icons")
✦ is the Workflows page icon, the "Add a mission" prompt, the "Now:" marker in an agent's chat and the Help section icon. It is also the most recognised "AI" glyph there is. Four meanings for one generic symbol.
Pictures: `03a-sparkle-mission.png`, `03b-sparkle-workflows.png`.

### 5. The same card on every page (antislop "Copy-Paste Feature Cards", "Uniform Section Rhythm")
Library skills, connectors, Schedule routines, Settings providers, Browser sites and the Help topics all use one shape: an icon tile, a title, a grey line and links on the right. Swap the words and the pages are interchangeable. The Usage page is the only one with its own shape, and it reads best.
Picture: `08-same-card-every-page.png`.

### 6. One beige, one spacing, one weight (antislop "Uniform Spacing", "Sterile Default")
- Ground, panels and cards are three beiges a few percent apart.
- Spacing is the same 8–12 points everywhere.
- Type is Inter at nearly one size: the room name is barely larger than a message, and the agent's role line sits at the same grey as every hint.
- With no focal point, the conversation, the reason the screen exists, has the same visual weight as the rooms list beside it.

Picture: `07-one-beige-whole-screen.png`.

### 7. Badge stacking (antislop "AI Capsule Badges")
- The top bar shows "1 working · 3 queued •", a green dot inside a green pill, beside a bell in its own tinted square.
- The rail shows a "2" bubble on Work.
- The room list shows an orange "2" next to a name, plus stacks of tiny faces and a green "Everyone answers" under every room.

Each one is fine alone; together they read as dashboard decoration.
Picture: `06-badge-stack-top.png`.

### 8. Thin, uniform line icons in tinted squares (antislop "Lucide Icons")
The rail, page headers and card tiles all use one thin rounded stroke at one weight, often inside a pale tinted rounded square: the default "app icon in a box" look. They're hand-drawn (no icon library), but they read as one.

### Smaller ones
- **Grey centred notices.** "The room stopped before everyone answered…" is a bordered, centred grey box in the middle of the chat. It reads as an error template, not as the room talking (`05-grey-notice-box.png`).
- **Wordy defaults in the chrome.** Several page subtitles and empty states explain the feature in two lines where a label would do. For example, "Short notes that outlast the chat. Agents read them and can add their own." sits permanently over the Board.
- **"Aa" in the top bar.** Its meaning isn't obvious without hovering.

## What already works (keep it)
- **The bird faces.** Drawn, specific, 8 birds × 12 colours: the one real identity motif. Keep them in every direction, larger and used with more confidence.
- **Ask-first cards.** Clear question, clear buttons, and they carry real weight. They deserve to be the one loud thing on a screen.
- **Live status.** The progress line under an agent, "Quill is working" and the Now line make the app feel alive. Keep the information and lose the pill wrapping.
- **Usage.** It has its own shape (charts, a donut, a heat strip), and it's the least generic page.
- **The words.** The interface copy is plain and honest: no buzzwords, no fake numbers, no em-dash hype.
- **Dark mode.** It has real slate tones, not just inverted beige.

## What a redesign has to do (from the above)
1. One surface per screen, divided by hairlines and space, not by boxes.
2. Capsules only for things you can toggle. Facts become plain text with typographic weight.
3. One accent, reserved for "this needs you" (Ask-first cards, the unread mark, Send when ready).
4. One focal point per screen, which is the conversation in a room or a chat.
5. A real type hierarchy: a second face or a real size scale.
6. An identity motif drawn from the rookery idea (the birds, the nest, the evening), used sparingly.
7. No ✦. Give each idea its own mark, or none.

## Three directions (mock-ups, nothing rebuilt)

Pictures are real egui renders of a sample room with the Board open, at 1300×860: `rookery --mock a|b|c[-dark] --screenshot x.png`. The code is `app/src/mock.rs`, and is reachable only in screenshot/try mode. The messages are a made-up sample. Faces come from Mac system fonts, loaded only for the mock pictures. Files are in `checks/slop-2026-12-20/directions/` (with `sheet.png` side by side).

| | A Dusk Perch | B Field Guide | C Gate Yellow |
|---|---|---|---|
| Idea | Evening, the birds come home to one wire: the room's turn order *is* the picture | A naturalist's plate: each bird named, captioned, its words set as margin glosses | Airport wayfinding: one yellow band says what needs you now; everything else is black and white |
| Dials E/R/M | 2 / 2 / 2 | 1 / 3 / 1 | 3 / 2 / 1 |
| Type | Iowan Old Style Bold for names and headings + SF Pro for body | Charter (roman, italic, bold) throughout | Avenir Next (regular to bold); counts set very large |
| Palette | Dusk lavender ground, ink-navy rail; ember orange only where you must act | White paper, black ink, one rust for "needs you" | White/grey, black rail; yellow only for "go here now" |
| Structure | Rail, plain lists, one chat surface, board on the ground; no cards | Word index (no icons), members plate, ruled board margin | Black rail, plain lists, the band, a "Next" route line, board with big counts |
| Motif | The perch: a sagging wire, the speaking bird lifted, waiting birds dimmed | The plate and its captions | Arrows and the next-in-turn route, gate-style counts |
| Icons | Today's drawn marks, larger, no tinted squares | None: words do the job | White pictograms on black; the current one gets a yellow square |

The direction roll (Impeccable concept-seed, key 3f589a8d) dealt the airport-signage world; that is C. Dark: A only.

---

## Recheck after Dusk Perch (2026-12-20, later the same day)

Pictures: `checks/duskperch-2026-12-20/` (pairs in `pairs/`, sheets `sheet-before-after.png`, `sheet-light.png`, `sheet-dark.png`).

| # | Finding | Now | How |
|---|---|---|---|
| 1 | Boxes in boxes | **Resolved** | Panes meet at a 1px hairline; side panes on the ground, work on the surface. Room rows, board notes, Settings groups, Usage blocks and messages have no box. A box is left only where its fill means something (needs-you cards, the jot field, code). |
| 2 | Pills on everything | **Resolved** | `pill_frame` has no fill; filters are words with an underline when on; facts are plain text; the room's member capsules became the wire. Radii 6/8/10. |
| 3 | One accent on every action | **Resolved** | Actions are ink on a faint wash. Dusk indigo is the one interactive colour (links, focus, the main button). Ember orange is only on needs-you cards and their answer button. Amber and Iris accents are retired. |
| 4 | The sparkle does four jobs | **Resolved** | ✦ means Workflows only. "Now:" uses Play, missions nothing, Help its own ring mark, questions the bell, name suggestions Restore. |
| 5 | The same card on every page | **Resolved** | Each page has its own shape: the wire (rooms), ruled columns (board), warm column (Work), hairline blocks (Usage), headed groups (Settings). No icon-tile card template. |
| 6 | One beige, one spacing, one weight | **Resolved** | Navy rail, lavender ground, lighter surface; Iowan Old Style for names and headings over SF Pro; 26/24/20/16/14 heading scale; panes 20×16, pages 28×18. |
| 7 | Badge stacking | **Resolved** | Top-bar status is plain words with no pill; no "Everyone answers" under every room (only the exception is said); the bell has no tile. One unread count stays per room (P3 in the critique). |
| 8 | Line icons in tinted squares | **Resolved** | `tile_at` draws the mark alone; rail marks are 22pt in rail ink with a bar for the current page. |

Smaller ones: the grey centred notice is now left-aligned Fog text (resolved). "Aa" in the top bar and two-line subtitles are not changed (outside the look; listed in the critique).
