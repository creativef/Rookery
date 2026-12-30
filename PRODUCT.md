# Product

<!-- impeccable:product-schema 1 -->

> Draft written by Claude on 2026-12-17 from docs/plan.md, the code and facts David has given. Lines marked **DRAFT, please confirm** are my inference and need David's yes.

## Platform

macos

(A native macOS desktop app: Rust + egui/eframe 0.29, one window. Impeccable's schema offers only web, ios, android or adaptive; none fits, so this records the truth instead of picking the nearest. Windows or Linux later: **DRAFT, please confirm** — assumed not planned.)

## Users

David, running several AI agents on his own projects from one window instead of juggling terminals. He hands out work, watches it happen, and steps in when an agent asks.

Other people (friends, a team, buyers) later: **DRAFT, please confirm** — assumed no, for now.

## Product Purpose

Rookery is a local-first workspace where several AI agents work side by side and together. Each agent runs a real engine — Claude (Anthropic) or Codex (OpenAI) through the CLI David already has signed in, or OpenRouter, DeepSeek or a local or custom provider — in its own folder, at its own permission level, with its own chat, queue, memory and browser. Agents message each other, meet in rooms with a shared board, run as steps of workflows, and start on a schedule.

Success: David gives out work, sees it happen live, is asked before anything risky, and gets results without babysitting terminals.

## Positioning

- **Local-first, not offline.** Agents, chats, rooms, memory and settings stay on the Mac (`~/Library/Application Support/Rookery/state.json`; an older `openbot` folder is copied there on first open); only model calls go online.
- **It drives the engines David already pays for.** Claude and Codex run through their own CLIs, so Rookery never sees or stores their sign-in tokens. API keys for key-based providers live in the macOS Keychain.
- **Agents that work together, safely.** Messaging, rooms, memory and a watchable browser, all behind three permission levels that each engine's own sandbox enforces.

## Operating Context

- One window: a text panel on the left (menu: Home, Rooms, Work, Library, Search, Settings) and the drawn house on the right. An agent's chat and a room's talk sit in the text panel beside their room; rooms add a board. Work holds Today, Schedule, Workflows and Costs; Library holds Skills, Shared files, Tables, Connections, Backups and Browsers.
- Long-running work: a run can take minutes, so the window shows live progress and never freezes.
- Interruptions come as cards: approvals ("Ask first"), sign-in hand-offs and new-site checks in the browser.
- Rookery is a rebuild of David's older Electron app **OpenBot**. Learn from what it did; never make Rookery look the same.

## Capabilities and Constraints

- Permission levels: Inside its folder, Ask first (the default), Act freely. Every risky step at Ask first shows a card before it happens.
- Stop always ends a run and everything it started.
- No secret (token, key, saved login) in state.json, the logs or a screenshot sent to a model.
- Resizing or dragging panes never hides content (minimum window 980×640).
- The text size and the interface size can each be adjusted.
- Proven by `docs/behaviors.md`: 38 behaviors, run for real on this Mac, all green (2026-12-15).
- Undecided: spending caps per agent; whether a cheap "router" model picks which agent wakes.

## Brand Commitments

- Name: **Rookery** (a rookery is a colony of nesting birds). Name final: **DRAFT, please confirm.**
- Agents are shown as drawn bird faces (8 birds × 12 colours). Binding: **DRAFT, please confirm.**
- Safety is part of the identity: it asks first by default, uses approval cards, and keeps keys in the Keychain.
- The bar is excellence, not "good enough": elegant, inviting, and easy to find things in. Screens are rich and alive from day one; no thin, empty dashboards (an earlier Usage page with empty states and thin gauges was rejected).
- Plain, direct words in the interface: say what something does; no jargon or hype. **DRAFT, please confirm.**
- The look is **The house** (David's pick, 2026-12-23; it replaced Dusk Perch): a cutaway house where each agent has its own room and you can see what it is doing, a menu column beside it, day and evening colours that follow the clock, and orange only for what needs the person. A room of agents is one table; Work is a row of windows over five columns. Text is large (body 16 pt, nothing under 14) and screens show less rather than shrink. The old Dusk Perch look, its accent colours and "Your own theme" are removed from the code. Details in `DESIGN.md`.

## Evidence on Hand

- `docs/behaviors.md` and `checks/harden-2026-12-15/`: real-run results.
- Screenshots of the real app in `checks/` (alignment, resize, browser).
- Absent, and not to be invented: users, testimonials, reviews, pricing, download counts, press.

## Product Principles

1. **Watchable, not hidden.** Show what agents are doing as it happens, and keep it easy to step in.
2. **Ask before acting.** A safe default with a clear card beats a clever shortcut.
3. **Yours stays yours.** Work stays on the Mac; Rookery never holds sign-in tokens.
4. **Easy to find.** Every agent, room, run and setting is one obvious step away.
5. **Alive from day one.** Every screen shows something useful before there is much data.

## Accessibility & Inclusion

- Text meets 4.5:1 contrast in Day and Evening (Match the Mac and By the clock pick between them); tested in code. There is no custom palette any more.
- Nothing is drawn under 14 pt at the default text size; tested in code.
- Adjustable text and interface size; no italics.
- Colour-blind-safe status colours and full keyboard use: **DRAFT, please confirm** — not yet established.
