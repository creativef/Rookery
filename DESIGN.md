---
name: Rookery
description: A local-first house for many AI agents, drawn in egui on macOS. Look: The house, in Day and Evening.
colors:
  ground-day: "#F4F8F5"
  ground-evening: "#0B2B29"
  panel-day: "#FFFFFF"
  panel-evening: "#0F3331"
  soft-fill-day: "#EAF2EC"
  soft-fill-evening: "#1D514C"
  hairline-day: "#D5E3DA"
  hairline-evening: "#2B605A"
  ink-day: "#14302E"
  ink-evening: "#FDF3DC"
  fog-day: "#51645F"
  fog-evening: "#A9CDC3"
  go-day: "#B83228"
  go-evening: "#FFCF6B"
  on-go-day: "#FFFFFF"
  on-go-evening: "#221808"
  ember-day: "#A63C08"
  ember-evening: "#FFA66E"
  ember-wash-day: "#FDE3D2"
  ember-wash-evening: "#3D3A2C"
  ask-orange: "#F26A1B"
  ask-ink: "#2A0F00"
  ask-soft: "#FFD9BF"
  coral-day: "#B3261E"
  coral-evening: "#FFA699"
  laurel-day: "#186A40"
  laurel-evening: "#8FE0AE"
  blue-day: "#1F6AA8"
  blue-evening: "#9FD0F0"
  clay-day: "#8A5A3C"
  clay-evening: "#E0B48C"
typography:
  display:
    fontFamily: "Familjen Grotesk SemiBold, Inter SemiBold"
    fontSize: "33pt"
    fontWeight: 600
  headline:
    fontFamily: "Familjen Grotesk SemiBold, Inter SemiBold"
    fontSize: "29pt"
    fontWeight: 600
  lede:
    fontFamily: "Familjen Grotesk, Inter"
    fontSize: "19pt"
    fontWeight: 400
  title:
    fontFamily: "Familjen Grotesk SemiBold, Inter SemiBold"
    fontSize: "18pt"
    fontWeight: 600
  label:
    fontFamily: "Familjen Grotesk SemiBold, Inter SemiBold"
    fontSize: "17pt"
    fontWeight: 600
  body:
    fontFamily: "Familjen Grotesk, Inter"
    fontSize: "17pt"
    fontWeight: 400
  body-small:
    fontFamily: "Familjen Grotesk, Inter"
    fontSize: "15pt"
    fontWeight: 400
  mono:
    fontFamily: "egui monospace"
    fontSize: "15pt"
    fontWeight: 400
rounded:
  bar: "2px"
  inner: "6px"
  card: "8px"
  tab: "9px"
  outer: "10px"
  button: "10px"
  menu: "12px"
  ask: "14px"
  sheet: "18px"
spacing:
  hairline: "1px"
  item: "8px"
  card: "12px"
  pane: "20px 16px"
  frame: "24px"
  button-x: "18px"
components:
  button-go:
    backgroundColor: "{colors.go-day}"
    textColor: "{colors.on-go-day}"
    typography: "{typography.label}"
    rounded: "{rounded.button}"
    padding: "0 18px"
    height: "44px"
  button-go-evening:
    backgroundColor: "{colors.go-evening}"
    textColor: "{colors.on-go-evening}"
  button-soft:
    backgroundColor: "{colors.soft-fill-day}"
    textColor: "{colors.ink-day}"
    typography: "{typography.label}"
    rounded: "{rounded.button}"
    padding: "0 18px"
    height: "44px"
  menu-item:
    textColor: "{colors.fog-day}"
    typography: "{typography.label}"
    rounded: "{rounded.card}"
    height: "40px"
  menu-item-current:
    textColor: "{colors.ink-day}"
  page-tab:
    textColor: "{colors.fog-day}"
    typography: "{typography.label}"
    rounded: "{rounded.tab}"
    padding: "0 13px"
    height: "40px"
  page-tab-current:
    backgroundColor: "{colors.soft-fill-day}"
    textColor: "{colors.ink-day}"
  ask-card:
    backgroundColor: "{colors.ask-orange}"
    textColor: "{colors.ask-ink}"
    rounded: "{rounded.ask}"
    padding: "13px"
  ask-button-allow:
    backgroundColor: "{colors.ask-ink}"
    textColor: "{colors.panel-day}"
    rounded: "{rounded.button}"
    height: "44px"
  ask-button-other:
    backgroundColor: "{colors.ask-soft}"
    textColor: "{colors.ask-ink}"
    rounded: "{rounded.button}"
    height: "44px"
  agent-row:
    textColor: "{colors.ink-day}"
    rounded: "{rounded.button}"
    height: "46px"
  my-message:
    backgroundColor: "{colors.soft-fill-day}"
    textColor: "{colors.ink-day}"
    rounded: "{rounded.ask}"
    padding: "11px 16px"
  float-card:
    backgroundColor: "{colors.panel-day}"
    textColor: "{colors.ink-day}"
    rounded: "{rounded.sheet}"
    padding: "20px 24px"
  notice:
    backgroundColor: "#2A1606"
    textColor: "#FDF3DC"
    rounded: "999px"
    padding: "9px 14px"
---

# Design System: Rookery

## Overview

**Creative North Star: "The house"**

Rookery is a cut-away house full of birds. Each agent is a bird with its own room, and the bird shows what the agent is really doing: it works while its agent runs, sleeps when it rests, and raises a wing when it needs the person. The window is split in two. On the left is a plain white (or deep green, in the evening) text panel with the menu, the words and the buttons. On the right is the scene: the house on Home, one room when you step into an agent, a table when you open a room. An agent's page shows its room when there is nothing to look at, and its work when there is. Work and Library put a strip of the scene above the page instead.

The scene is bright, flat and drawn: wallpaper patterns, wooden floors, a red tiled roof, a town and hills behind. The text panel is the opposite: quiet, one green-grey family of colours, no boxes inside boxes, and only two colours that ask for attention. Red (gold in the evening) means "go"; orange means "this needs you". The whole app has one look in two times of day, Day and Evening, and the scene eases between them.

Every moving thing in the house shows something true. Stacks of paper count finished jobs, smoke from the chimney counts who is working, a paper plane is a real message between two agents, and the moon in the night shift moves with the shift's own clock. Nothing moves for decoration alone.

**Key Characteristics:**
- Text on the left, the drawn house on the right.
- One look, Day and Evening, with every colour given as a pair.
- Familjen Grotesk everywhere, set large: body 16 pt, secondary 15 pt, nothing under 14 pt.
- One "go" colour and one "needs you" orange; everything else is ink, fog and soft fill.
- Flat: hairlines and soft fills, no boxes in boxes.
- The scene only moves to tell the truth, and holds still under Calm or Reduce Motion.

## Colors

A calm green-grey text world beside a bright drawn house, with red-or-gold for "go" and orange kept for the person.

### Primary
- **Go red / Go gold** (go-day #B83228, go-evening #FFCF6B): the one main button on a screen (New agent, Send), the line under the current menu item, the focus ring, links, selection, unread counts. White words on the red by day, dark ink (#221808) on the gold in the evening.

### Secondary
- **Ember** (ember-day #A63C08, ember-evening #FFA66E): orange words and the dot on the menu when something needs the person; Work's "Needs you" column title and its tags.
- **Ember wash** (ember-wash-day #FDE3D2, ember-wash-evening #3D3A2C): the ground behind a needs-you card on Work.
- **Ask orange** (#F26A1B) with **ask ink** (#2A0F00) and **ask soft** (#FFD9BF): the needs-you card on Home and in Just watch. Same in both modes. "Allow once" is ask ink with white words; the other answers are ask soft with ask ink.

### Neutral
- **Ground** (ground-day #F4F8F5, ground-evening #0B2B29): behind side panes and under controls at rest.
- **Panel** (panel-day #FFFFFF, panel-evening #0F3331): the text panel and every page. Cards use the same colour, so they draw no box.
- **Soft fill** (soft-fill-day #EAF2EC, soft-fill-evening #1D514C): quiet buttons, inputs, hover, the current tab, your own message bubble.
- **Hairline** (hairline-day #D5E3DA, hairline-evening #2B605A): 1 px lines between panes and under the tab row.
- **Ink** (ink-day #14302E, ink-evening #FDF3DC): all main text.
- **Fog** (fog-day #51645F, fog-evening #A9CDC3): the one secondary text colour (job lines, hints, menu items not selected).

### Status
- **Laurel** (laurel-day #186A40, laurel-evening #8FE0AE): running, done, OK.
- **Coral** (coral-day #B3261E, coral-evening #FFA699): errors and Stop.
- **Blue** (blue-day #1F6AA8, blue-evening #9FD0F0): information, and Codex.
- **Clay** (clay-day #8A5A3C, clay-evening #E0B48C): Claude's own colour in costs, so its spend never reads as a warning.

### The scene's colours
The house has its own fixed palette, drawn, not themed: nine room wallpapers with a day and an evening shade each (Writing room #F5C344/#C98A2C, Library #3F9C8F/#2D7A74, Checking room #EF7F73/#B9525C, Workshop #6FA8DC/#3F6FAE, Reading room #8FBF5A/#5F8F48, Kitchen #F7A072/#A85A48, Planning room #B99BE0/#6A5599, Post room #E9D9A8/#A08A5C, Studio #F4B6C6/#A8607A), wood floors (#A5673F day, #6D4136 evening), and twelve bird plumages of three colours each (body, shade, belly): Marigold, Violet, Fern, Ember, Cornflower, Blush, Lime, Sand, Plum, Teal, Slate, Ink. Name tags in the scene are dark (#1C2B2A) on white paper.

### Named Rules
**The One Orange Rule.** Orange only ever means "this needs you": an approval, a question, a hold. It is never decoration and never a plain button. In the scene, the same orange is the bird's "!" bubble.

**The One Go Colour Rule.** A screen has one main action, filled in go red (go gold in the evening). Every other button is soft fill. Rooms, the browser and links use the same colour; there are no extra accent colours.

**The Pair Rule.** Every interface colour is a day and evening pair, chosen together through `pick()` in theme.rs. A colour without its pair does not go in.

## Typography

**Font:** Familjen Grotesk (bundled, SIL Open Font License) in Regular, SemiBold and Bold, with Inter behind it for missing characters and egui's fonts behind that for symbols. Headings, names, buttons and the menu use SemiBold; reading text uses Regular. It is a friendly grotesk with a little warmth, set large and never in italics.

Sizes in the code are design sizes passed through `ts()` (`base_size` in theme.rs). At the default text size, anything asked for under 14 becomes secondary text at 15 to 15.5 pt, 14 to 16 becomes body at 16 to 17 pt, and 16 and up grows by 10%, so order is kept and nothing renders under 14 pt. The person's Text size setting (Settings > Appearance, and Cmd + / − / 0) then scales everything. Show less, not smaller: details that don't need to be read at a glance go behind hover, a "?" or About, never into smaller type.

### Hierarchy
- **Display** (SemiBold, 33 pt, design 30): the greeting on Home ("Good afternoon"), page titles such as Rooms.
- **Headline** (SemiBold, 29 pt, design 26): egui headings in forms and sheets.
- **Lede** (Regular, 16.5 pt, design 15): the line under a title ("1 working, 2 need you.").
- **Title** (SemiBold, 17.6 pt, design 16): agent and room names in rows, "Quill needs you".
- **Label** (SemiBold, 16.75 pt, design 15.5): the menu, page tabs, every button.
- **Body** (Regular, 16 pt, design 14): job lines, card text, chat text.
- **Secondary** (Regular, 15 to 15.5 pt, design under 14): hints, counts, the small line under a name. This is the floor.
- **Mono** (egui monospace, 15 pt): code and paths.

### Named Rules
**The Fourteen Rule.** Nothing is drawn below 14 pt at the default text size. Every size goes through `ts()` (or `text_font`, `heading_font`, `mono`); a raw font size in interface code is a bug.

## Layout

- **Smallest window:** 980 x 640 (set in main.rs). Every screen must fit there with nothing hidden or overlapping.
- **The frame:** on Home, an agent and a room, a fixed text panel on the left (400 px wide, 372 px under 1000 px; an agent or a room gets 54% of the window, between 360 and 700 px) and the scene filling the rest. Nothing in the text panel may push into the scene. When an agent has work open, the chat takes 42% (at least 380 px, times the text size) and the work the rest (at least 480 px); the line between them drags, moves with the arrow keys, and goes back on a double-click. When both don't fit, Chat and Changes take turns. Other pages put the menu and page tabs in a head strip and the page below it.
- **Margins:** the text panel has 24 px left and right, 14 px top, 18 px bottom. Pages have 24 x 16 px. Panes inside a page have 20 x 16 px.
- **Pages beside the scene:** New agent and Edit agent, the night shift (setup, the run and the morning report) and the welcome are pages in the text panel, not sheets: the scene beside them shows the result live (the bird in its room, the evening house with the moon, the house filling as birds move in).
- **One shell for the rest:** Work (Today, Schedule, Workflows, Costs), Library (Skills, Shared files, Tables, Connections, Backups, Browsers) and Settings (General, Appearance, Notifications, Providers, Keyboard, This Mac, Help, plus its search) all put their sections as page tabs under the menu, and every page opens with a title, one plain line, and the long explanation behind a "?".
- **Rhythm:** 8 px between items; 12 px inside a card; 12 px between the menu and the page. Groups are set apart by space, not boxes.
- **Panes** meet at a 1 px hairline (`GUTTER`), never a gap with a box around each.
- **Just watch:** hides the text panel so the house fills the window. A "Show panels" button sits at top left; Esc brings the panels back. A needs-you card still shows in the corner.
- **Text to 140%, zoom to 200%:** Text size runs 85% to 140%; interface zoom runs 75% to 200%. At 140% text and in the 980 x 640 window, lines wrap or truncate with an ellipsis; they never spill or overlap.

## Elevation & Depth

Flat. Pages have no drawn shadows: depth comes from the panel against the ground, the soft fill and 1 px hairlines. A card in a page has no fill or line of its own unless the fill means something (a wash, a state).

Anything that floats over the window (a question, a sheet, a menu, a small window) is a sheet of paper: the panel colour, solid, a faint hairline, 18 px corners (12 px for menus) and a warm, wide, low shadow (`float_frame` and `sheet_shadow` in theme.rs), so its words never sit on what is behind. Behind a sheet the house dims to a warm dusk (`scrim`), never a cold grey.

The scene has its own depth: layered drawing (sky, town, house, rooms, birds), a dim wash over rooms in the evening, and warm lamp light in lit rooms.

### Named Rules
**The No Boxes in Boxes Rule.** A card on a page with the page's own colour draws nothing. Only floats, inputs and drop targets get an outline.

## Shapes

Gently rounded. Small marks use 6 px, cards 8 px, page tabs 9 px, buttons, fields and rows 10 px, menus 12 px, the needs-you card and message bubbles 14 px, and sheets 18 px. Only notices and the "+N" tag are fully round. Thin bars and gauge cells use 2 px. The menu's current item is marked with a straight 3 px line along its bottom. Agents' faces are round, drawn birds (head and shoulders) at 46 px in rows and cards. Scene tags are small paper labels with 5 px corners.

## Components

### Buttons
Big and easy to hit. 44 px tall, 10 px corners, 18 px either side of the words, label type.
- **Go** (one per screen): go colour fill, white or dark ink words.
- **Soft** (everything else): soft fill, ink words.
- **Hover:** the fill moves 8% toward the word colour. **Focus:** a 2 px go-colour ring, 2 px outside the control. **Disabled:** faded fill and words.

### Menu
Home, Rooms, Work, Library, then Search and Settings as drawn icons, along the top of the text panel. Items are 40 px tall (or 2.2 times the label size, if bigger). Not selected: fog words. Hover: soft fill, 8 px corners. Current: ink words with a 3 px go-colour line under it. A small ember dot (4.5 px) sits by an item when something there needs the person. When the window is narrow, the words shrink, never below 14 pt.

### Page tabs
Under the menu on Work (Today, Schedule, Workflows, Costs), Library and Settings. 40 px tall, 13 px either side, 9 px corners. Current tab: soft fill and ink words; others fog. A hairline runs under the row.

### Work
The bird windows run across the top, one for every agent, resting ones included, and they stay clear of the Filter tag; one dark "Filter" tag on the bricks holds the room, the source and "only what needs me" (its word counts the filters in use). Ordinary jobs are plain rows on the page; only what needs the person keeps a coloured card with its answers in sight. A queued or finished job shows its buttons (move to the front, cancel, open chat, copy) on hover or keyboard focus; a failed job keeps Retry in sight. Each card shows the agent's face at 32 px; in a narrow column the state word ("done 17:09") moves under the name so neither is cut. Ideas stays in reach but speaks softer: a regular-weight title and fog room tags.

### Costs and Schedule
Costs answers one question first: what today cost, in a big figure, and who spent it, one row per agent with its face and a bar. "Over time" (charts, plans, rooms) sits below. Schedule reads as today: every start between midnight and midnight with the agent's face, earlier ones faded, a "now" line at the clock; routines that fire every few minutes or on a file or call are listed once under "All day". Every routine follows, with its switch; its other actions show on hover or focus.

### Workflows
Steps are drawn to the text size: boxes, their gaps and their words all grow together, so at 140% nothing runs out of a box. Every step can be reached with Tab, moved with the arrows (Shift for bigger moves) and removed with Delete.

### Needs-you card
The ask orange card: 14 px corners, 13 px inside, the bird's face (46 px), "[Name] needs you" in title type, the question in body type, then the answers: "Allow once" (ask ink, white words), "Don't allow" and "Open" (ask soft, ask ink words). It always comes first on Home. On Work, the same need is a card on ember wash with ember words.

### Work beside the chat
A finished job's changes open on the right of its agent's page and stay until closed with the cross or Esc. The side never changes under the pointer: newer changes wait behind "Newer changes". "Undo this run" is a soft button here. Rooms keep the sheet.

### Requests above the message box
What waits on the person sits just above the message box, oldest first, one at a time, with "1 of 3 waiting for you" and Next. One too tall to fit there stays at the end of the chat, so its answers are always in sight.

A job waiting for a usage limit is one line of grey text above the message box: what it waits for, the time, and two links, Try now and Don't wait. It is not a request, so it has no card and no ember.

### Agent rows
One per agent on Home: face, name (title type), the current job in fog (up to two lines). Rows are at least 46 px tall; hover gives a soft fill with 10 px corners. A small go-colour count shows unread messages ("9+" past nine).

### Messages
An agent's words sit on the page under its bird and name, with no bubble. Your own words sit on the right in a soft-fill bubble with 14 px corners and 16 x 11 px inside. System lines are fog. In a room a message's time shows only while the pointer or keyboard focus is on it; VoiceOver always reads it with the words.

### Room header
Title, one line under it, "..." and one **Members** button. Members holds who is in the room, who answers and who goes first, and the way to change them. "..." holds the board, the files, the night shift, share, save and archive. The board is also on the wall (a small cork board, one paper note per note, up to six) and the files are a stack of paper on the table; both open with a click or Tab and Return.

### Note page
The note leads, in body type at 17; then the discussion and the comments. Owner, due date and hand-over wait behind one line ("Owner, due date, hand over: owner Quill"). One main action, "Ask the room about it"; moving it, Discuss, Edit, Copy and Remove are in "...". Paging and close are quiet marks at the top; the arrow keys page too.

### @ list and file preview
The @ list is a small float: one line a member (face, name, handle in fog), the chosen row on a soft wash, never climbing over the room's header. A file preview is the picture on a sheet of paper over the dimmed house, its name in title type and Open, Show in Finder and close under it.

### Providers
Plain rows under a hairline: a neutral disc with the tool's first letter (never a company logo), the tool and company in title type, its state in fog, and how many agents use it.

### The house (signature)
The scene on the right. Home shows the whole house: three rooms to a floor, a new floor for every three agents, scrolling past nine. Each agent's room is one of nine kinds (writing room, library, checking room, workshop, reading room, kitchen, planning room, post room, studio), picked from its role or chosen in About. A room has a name tag on paper. Click a room to step in.
- **Birds:** eight kinds (Rook, Crest, Owl, Chick, Puffin, Heron, Parrot, Kiwi) in twelve plumages, from the agent's stored seed and colour.
- **Acts:** Work (pecks, wing moves; only while running), Think (looks up; waiting or queued), Ask (wing raised and an orange "!" bubble; needs the person), Talk (beak moves; answering in a room), Rest (eyes shut, slow breath; idle, stopped or paused), and Idle by day, off duty with a pastime of its own: tea, a plant, a book, or looking around.
- **A room** (group chat): one table with the members around it; the one answering speaks. Two to twelve fit, with "+n" beyond. The board hangs on the wall above the table.
- **Work's strip:** arched windows, one per agent, set in a brick wall; clicking one filters Work to that agent.
- **Library's shelf:** shelves of books across the top; an agent at work walks along them.
- **Evening:** the sky darkens, rooms dim, lamps glow, the moon rises.

### Floats
Sheets, questions, menus and small windows: paper (panel colour), a faint hairline, 18 px corners, 20 x 24 px inside, a warm shadow, and a title in headline type. Delete, restore and sign-in questions are solid sheets; any ask in them is orange. Short notices ("Archived Sage") are a dark ink pill with a gold tick, the same tag as "+N" on a room.

### The house's life (pass 5)

- **Rooms show real activity.** The engine's Tool and Text events pick a pose and one prop the bird keeps by it, so any room can show any of them: reading (open book), writing (writing slope, page filling), running a command (small humming machine, sparks), the web (turning globe), thinking (slow steps, dots rising), waiting on another agent (watching a door left ajar), answering (speech balloon). An unknown tool is plain work. A pose holds at least 2 s; eight quiet seconds read as thinking. Map: `activity.rs`.
- **Rooms remember.** One book spine per finished job on a wall shelf (two rows, then full); a failed job adds none. A finished job: the page arcs into the tray and the bird fluffs (1.5 s). A failed one: a quiet slump and a crumpled page. No points, streaks or badges.
- **Light.** "By the clock" follows the sky continuously (dawn, day, golden hour, dusk, night); the text panels still switch only between Day and Evening at 07:00 and 18:00. Words drawn on the scene sit on surfaces that snap between the two tested palettes, never on a half-way colour.
- **Seasons** (Settings › Appearance › Seasons, on by default): snow on the roof and garden and slow flakes behind the house from December to February; a string of lights on the eaves in December. Bulbs are red, gold, green, blue and white: never orange, which means "needs you".
- **Depth:** one light from the upper left; soft contact shadows under every bird; daylight through windows onto the floor; empty rooms dimmed, not blacked out.
- **Stepping in/out:** the room grows out of its place in the house (or shrinks back) over 350 ms; Calm and Reduce Motion cut straight across. The text panel never waits.
- **Things that open:** the shelf (finished jobs on Work), the tray (the latest answer) and the window (the agent's browser, when it has one; rooms built without a window get a round one). Each is a button with a VoiceOver name and a focus ring. Hovering or focusing a room on Home gives one line: what it is doing, for how long, today's cost, jobs finished.

## Do's and Don'ts

### Do:
- **Do** take every interface colour from theme.rs as a day and evening pair, and keep text at 4.5:1 or better on ground, panel, soft fill and ember wash in both modes. The test `text_colours_meet_four_and_a_half_to_one` in theme.rs checks this; extend it when adding a colour.
- **Do** pass every font size through `ts()` so nothing is under 14 pt at the default text size and the Text size setting works.
- **Do** check each screen at 980 x 640, at 140% text, at 200% zoom, and in Day and Evening.
- **Do** give every control a name VoiceOver can read (`widgets::named`, or a label), and keep every control reachable by Tab with the go-colour focus ring.
- **Do** keep the keyboard: Cmd 1 to 8 for Home, Rooms, Work, Library, Schedule, Workflows, Costs, Settings; Cmd K search; Cmd N new agent; Cmd , Settings; Cmd F search; Cmd + / − / 0 size; Esc to close or leave Just watch.
- **Do** keep motion calm: the scene asks for 20 frames a second only while something moves (8 when the window isn't in front), twice a second at rest (once when not in front), never while minimised, and not at all under Calm motion or the Mac's Reduce Motion. Home builds a frame in under 2 ms, even with a big workspace.
- **Do** make every moving thing in the scene stand for something true, and draw nothing when there is nothing to show.
- **Do** use plain words that say what a thing does.

### Don't:
- **Don't** use orange for anything that does not need the person.
- **Don't** put a second filled go button on a screen.
- **Don't** draw boxes in boxes: no fill or outline on a card that has the page's colour.
- **Don't** use italics, or a font size written straight into a FontId without `ts()`.
- **Don't** animate for decoration, or keep the scene moving when Calm or Reduce Motion is on.
- **Don't** bring back accent colours, the old Dusk Perch presets or "Your own theme": they are removed from the code (a person's saved colours and accent stay in state.json, unused, so an older Rookery can still read them).
- **Don't** let text in the left panel push into or cover the scene.
