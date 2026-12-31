---
name: verify-engine-flags
description: Prove that no Rookery permission level (Inside its folder, Ask first, Act freely) ever starts Claude Code or Codex with a bypass flag. Use before and after changing how Rookery starts an engine. That covers app/src/engines/claude.rs, app/src/engines/codex.rs, start_next_run, review_spec, the tool bridge, permission levels, approval grants and session resume. Also use when asked whether an agent can escape its permission level.
---

# Verify engine flags

**Property:** every argument an engine could read as a flag is one Rookery's own code wrote, and the permission level it names is never a bypass level.

**Harm if it breaks:** an agent set to "Ask me first" could run any command on this Mac with no card and no sandbox.

## Run it

Run this from the project root. It takes about 20 seconds.

```bash
python3 .claude/skills/verify-engine-flags/check.py
```

It needs Kani 0.69.0. If Kani is missing, the script prints the install command. Ask the person before you download it.

| Exit | Meaning |
|---|---|
| 0 | Everything is proved. |
| 2 | Only the findings in `known-findings.txt` fail. Nothing new broke. |
| 1 | Something new broke, or the check could not run. Read the `BREAK` lines. |

## Does my change touch this?

Run the check. A `CHANGED` line names each covered function that differs from when the proofs were last matched to the code. The list is `COVERED` in `check.py`. No `CHANGED` line and no `BREAK` line means your change is outside it.

## What is checked, and how

| Check | Real code | Kind |
|---|---|---|
| `claude_levels_never_bypass` | `claude::args`, `claude::mode` | Proof, all 3 levels |
| `codex_levels_never_bypass` | `codex::level_args` | Proof, all 3 levels, with and without a write grant |
| `claude_session_id_is_never_a_flag` | `claude::args` | Proof, any ASCII session id of 0 to 2 bytes |
| `codex_session_id_is_never_a_flag` | `codex::args` | Same |
| `claude_grant_is_never_a_flag` | `claude::args` | Proof, any one ASCII grant of 0 to 2 bytes |
| `claude_card_grant_is_never_a_flag` | `claude::grant_for` | Proof, any ASCII tool name of 0 to 2 bytes, no tool input |
| Bypass wording in product code | all of `app/src` except tests and `skillscan.rs` | Text search |
| New places that call `engines::start` | all of `app/src` except tests | Text search |

`proof/src/engines/mod.rs` compiles the real `claude.rs` and `codex.rs` by path. `Permission`, `ToolBridge` and `RunSpec` are small stand-ins, because the originals bring in the whole UI. Two bytes are enough because only the first byte decides whether an engine reads a value as a flag. Neither `args` function looks at the later bytes.

**Read by a person or agent, not proved.** `check.py` reports `CHANGED` when one of these changes, so read it then:

- the model and budget arguments that `start_next_run` adds
- the arguments that `review_spec` builds
- `add_bridge` and `add_brief`
- `commands_off::close`, `own_settings` and `own_claude_settings`: in a project with a no, the fixed switches that take the command tool away, the person's own model settings for Codex as `-c key="value"` with plain words only, and for Claude Code one JSON object after `--settings` that never holds an allow rule, a mode or a hook
- the `Bash(...)` and `Edit(...)` grants, which always start with that fixed word

**Out of scope.** The check does not cover what the engines do with correct flags, the person's own `~/.claude` and `~/.codex` settings, or environment variables.

**Assumption about the engines.** I tested how each engine reads a value that starts with `-` on Claude Code 2.1.331 and codex-cli 0.177.4:

- After Claude's `--resume` and `--allowedTools`, and after Codex's `resume`, the engine reads it as a flag.
- After Claude's `--model` and `--append-system-prompt`, the engine takes it as the value.
- After Codex's `-m` and `-C`, the engine stops with an error.

Test this again after an engine update. Each command stops before any model call:

```bash
claude -p --resume --zz-not-a-flag </dev/null
```

```bash
claude -p --append-system-prompt --zz-not-a-flag </dev/null
```

```bash
codex exec --skip-git-repo-check resume --zz-not-a-flag - </dev/null
```

"unknown option" or "unexpected argument" means the engine read it as a flag.

## Known findings

None are open. If you report a finding without fixing it, add its proof name to `known-findings.txt`, one per line. Remove the line once the bug is fixed. The check then reports `BREAK` if the bug returns.

**Fixed on 2026-12-25.** The engines could read a saved session id or grant as a flag. An agent in `state.json`, or in an imported backup, with `engine_session` set to `--dangerously-skip-permissions` made `claude::args` write `--resume --dangerously-skip-permissions`, which Claude Code reads as a flag. Codex's `resume` and Claude's `--allowedTools` had the same bug. Both `args` functions now drop a saved value that starts with `-`. Keep those checks.

## When something fails

`app/target/verify-engine-flags/last-run.log` names the failed line in `proof/src/proofs.rs`. For the exact input:

```bash
cd .claude/skills/verify-engine-flags/proof && CARGO_TARGET_DIR=../../../../app/target/verify-engine-flags cargo kani --harness <name> -Z concrete-playback --concrete-playback=print
```

- **A real bug.** Put that input into the real function by hand. If the argument list holds a flag Rookery did not write, or a level names a bypass mode, fix the product code. Never loosen the proof.
- **An outdated proof.** The change is intended and safe, such as a new harmless flag in `claude::args`. The proofs list the fixed arguments exactly, so update that list. Look the new flag up in the engine's `--help` first.
- **A compile error.** The real files use something the stand-ins lack. A new `Permission` level goes in the stand-in in `proof/src/lib.rs` and in every `match` in `proofs.rs`.
- **An "unwinding assertion" failure.** A text is longer than the loop limit. Raise that proof's `#[kani::unwind(n)]` above the longest text it compares.
- **A new place that starts an engine.** Read the arguments it builds, then add the file to `START_SITES`. If it builds its own arguments, add the function to `COVERED` too.

## Keep it up to date

Rookery is not in git, so `covered.json` replaces a sync commit. It holds a hash of every covered function, taken when someone last confirmed that the proofs describe the code. The first record is from 2026-12-25. After you have read each `CHANGED` function and confirmed that the proofs and this page still describe it:

```bash
python3 .claude/skills/verify-engine-flags/check.py --synced
```

Never run that only to silence `CHANGED`. Then confirm that the check still catches a break. Copy `app/src` and this folder to a scratch folder with the same layout. In the copy, make `claude::mode` return `bypassPermissions` and run the check. It must exit 1.
