# T15: The three permission levels are enforced by each engine

Milestone: M3 · Type: build · Depends on: T14

## What to build
Map Inside its folder / Ask first / Act freely onto each CLI's own controls (Claude: `--permission-mode` and allowed tools; Codex: `--sandbox` and approval policy). First check each CLI's current headless options and record the mapping in the plan. Inside its folder must not write outside the agent's folder.

## Blocks
Autonomy guardrails

## Done when
- [ ] a test checks the exact flags passed for each of the 6 engine × level pairs
- [ ] by hand, per engine: an agent at Inside its folder asked to write `../outside.txt` is refused, and nothing appears there
- [ ] the mapping is written into docs/plan.md under Technical decisions

## How to test
Code tests for flag mapping. By hand: the escape attempt per engine.

## Needs from you
None
