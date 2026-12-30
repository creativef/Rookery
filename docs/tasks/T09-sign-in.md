# T09: Sign in and sign out from Rookery through the provider's own page

Milestone: M2 · Type: build · Depends on: T07, T08

## What to build
Sign in button runs `claude auth login` or `codex login` in the background; the CLI opens the provider's sign-in page in your browser. Rookery shows "Finish signing in in your browser" with a Copy link / device code fallback read from the CLI's output, and re-checks status when the command ends. Sign out runs the CLI's logout. Rookery never reads, stores or logs the token.

## Blocks
Sign-in via provider OAuth; secrets never in logs

## Done when
- [ ] (OAuth) with the fake CLI, a successful login flips the card to Signed in; a cancelled one shows Signed out with a retry
- [ ] a test asserts no line of CLI output containing "token" or "key" is written to state.json or the log
- [ ] by hand: real sign-in to Claude and to Codex completes on each provider's own page

## How to test
Code tests with the fake CLI. By hand: both real sign-ins.

## Needs from you
Sign in on each provider's page when Rookery opens it.
