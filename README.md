# Rookery

A local-first desktop roost for many AI agents, written in Rust with
[egui/eframe](https://github.com/emilk/egui).

**Local-first, not offline.** Your agents, chats, queues and settings live in
one file on this Mac. The thinking is done by real engines: when you send an
agent a message, its engine sends it to that engine's company to get the
answer.

| Engine | Company | How Rookery runs it |
|---|---|---|
| Claude | Anthropic | Claude Code (`claude -p`, headless) |
| Codex | OpenAI | Codex CLI (`codex exec --json`) |

Rookery never sees your password or token. You sign in from **Settings →
Engines**, which opens each company's own sign-in page in your browser; the
login stays with that tool (the macOS Keychain or `~/.codex`).

## What it does

- **Agents** with a name, role, instructions, engine, folder and one of three
  permission levels, each mapped onto the engine's own controls:

  | Level | Claude Code | Codex |
  |---|---|---|
  | Inside its folder | `acceptEdits`: edits in its folder; other commands, network and other folders refused | `--sandbox workspace-write` |
  | Ask first | manual: every change or command becomes an approval card; **Allow once** re-runs with exactly that action | `--sandbox read-only`; a blocked change becomes a card; Allow re-runs once with write access |
  | Act freely | `auto`: the engine's safety review approves or blocks each step | `--approve-for-me` |

  No level ever uses a bypass flag. An agent can't use your whole disk or home
  folder as its folder. Claude runs ignore settings, hooks and MCP servers that
  ship inside the agent's folder (`--setting-sources user --strict-mcp-config`).
- **Streaming replies**, tool cards, real token counts on the context gauge, and
  conversations that pick up where they left off.
- **Stop** ends the engine and every command it started. A run over 30 minutes
  is stopped automatically. Quitting mid-run pauses the agent instead of
  re-sending on the next start.
- **Queues** (20 waiting messages per agent), **attachments** (10 per message,
  50 per draft) and **context compaction** (at 80% of the
  window) have fixed limits.

## Scripted stand-ins

Older demo engines (Sol, Lumen, Verse, Halo, Kite, Lantern, Ember, "On this
machine", "Custom endpoint") reply from a local script and talk to no service.
They are hidden and quiet unless you turn on **Settings → Show scripted
stand-in engines**. The browser panel is a drawn preview; agents don't browse
yet.

## Build and run

You need Rust, plus whichever engine you want:

```sh
curl -fsSL https://claude.ai/install.sh | bash   # Claude Code
npm i -g @openai/codex                            # Codex
```

```sh
cd app
cargo run
```

Screenshots of one screen (deterministic, no sign-in checks):

```sh
cargo run -- --view settings --screenshot out.png
```

Views: `agents`, `channels`, `browser`, `settings`, `new`, `review`, `names`.

## Tests

```sh
cd app
./test.sh
```

`test.sh` runs everything except the speed tests in parallel, then the speed
tests alone (one at a time), and fails if either part fails. A plain
`cargo test` still runs them all together, but the speed tests can miss their
limits when they share the cores with the rest.

The engine tests use fake `claude` and `codex` scripts and recorded samples in
`app/tests/samples/`, so they cost nothing and need no sign-in.

## Persistence

State is saved to `~/Library/Application Support/openbot/state.json` every few
seconds and on exit. Attachment file paths are never written to disk.

## Plan and status

See `docs/plan.md` and `docs/tasks/index.md`.
