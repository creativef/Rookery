#!/usr/bin/env python3
"""Prove that no permission level hands an engine a bypass flag.

  check.py           run everything (about a minute)
  check.py --synced  record the covered code as reviewed, after you have
                     confirmed the proofs still describe it

Exit: 0 all proved, 2 only known findings fail, 1 anything else.
"""
import hashlib, json, os, pathlib, re, subprocess, sys

HERE = pathlib.Path(__file__).resolve().parent
APP = HERE.parents[2] / "app"
SRC = APP / "src"
RECORD = HERE / "covered.json"
KANI = "0.69.0"

# (file, first line of the item); the item ends at the closing brace with
# the same indent.
COVERED = [
    ("engines/claude.rs", "pub fn args("),
    ("engines/claude.rs", "pub const AGENT_TOOLS"),
    ("engines/claude.rs", "pub fn add_bridge("),
    ("engines/claude.rs", "pub fn add_brief("),
    ("engines/claude.rs", "pub fn budget_args("),
    ("engines/claude.rs", "pub fn mode("),
    ("engines/claude.rs", "pub fn grant_for("),
    ("engines/claude.rs", "pub fn spec("),
    ("engines/codex.rs", "pub fn level_args("),
    ("engines/codex.rs", "pub fn args("),
    ("engines/codex.rs", "pub fn spec("),
    ("engines/codex.rs", "pub fn add_bridge("),
    ("engines/commands_off.rs", "pub fn close("),
    ("engines/commands_off.rs", "pub fn own_settings("),
    ("engines/commands_off.rs", "const SWITCHES"),
    ("engines/commands_off.rs", "const RESTRICTED"),
    ("engines/commands_off.rs", "pub fn own_claude_settings("),
    ("engines/commands_off.rs", "fn tools_left("),
    ("engines/mod.rs", "pub fn start("),
    ("bridge.rs", "    pub fn claude_rules("),
    ("bridge.rs", "    pub fn claude_config("),
    ("bridge.rs", "    pub fn codex_overrides("),
    ("model/types.rs", "pub enum Permission "),
    ("model/types.rs", "pub fn chosen_model("),
    ("model/engine_run.rs", "    pub(crate) fn start_next_run("),
    ("memory.rs", "    pub(crate) fn review_spec("),
]
# Non-test files that start an engine. A new one needs its arguments read.
START_SITES = {"model/engine_run.rs", "memory.rs", "lessons.rs"}
# Any spelling of "no safety" either CLI accepts.
BYPASS = re.compile(r"bypassPermissions|dangerously-|danger-full-access|--yolo", re.I)
# The skill scanner lists these words to warn about them.
BYPASS_OK = {"skillscan.rs"}


def product_code(path):
    text = path.read_text()
    m = re.search(r"^#\[cfg\(test\)\]\s*\n(pub(\(crate\))? )?mod \w+ \{", text, re.M)
    return text[: m.start()] if m else text


def item(file, first):
    lines = (SRC / file).read_text().splitlines()
    hits = [i for i, l in enumerate(lines) if l.startswith(first)]
    if len(hits) != 1:
        return None
    i = hits[0]
    if lines[i].rstrip().endswith(";"):
        return lines[i]
    end = first[: len(first) - len(first.lstrip())] + "}"
    j = next((j for j in range(i + 1, len(lines)) if lines[j] == end), None)
    return None if j is None else "\n".join(lines[i : j + 1])


def hashes():
    out = {}
    for file, first in COVERED:
        body = item(file, first)
        out[f"{file}: {first.strip()}"] = hashlib.sha256(body.encode()).hexdigest()[:16] if body else "missing"
    return out


def main():
    now = hashes()
    if "--synced" in sys.argv:
        gone = [k for k, v in now.items() if v == "missing"]
        if gone:
            print("Not recorded. Update COVERED in check.py; can't find:", *gone, sep="\n  ")
            return 1
        RECORD.write_text(json.dumps(now, indent=1) + "\n")
        print(f"Recorded {len(now)} covered items.")
        return 0

    bad = False
    was = json.loads(RECORD.read_text()) if RECORD.exists() else {}
    changed = [k for k in now if now[k] != was.get(k)]
    if changed:
        print("CHANGED since the proofs were last matched to the code:", *changed, sep="\n  ")

    starts = set()
    for path in sorted(SRC.rglob("*.rs")):
        rel = path.relative_to(SRC).as_posix()
        if rel.endswith("_tests.rs"):
            continue
        code = product_code(path)
        if "engines::start(" in code:
            starts.add(rel)
        for n, line in enumerate(code.splitlines(), 1):
            if BYPASS.search(line) and not line.lstrip().startswith("//") and rel not in BYPASS_OK:
                bad = True
                print(f"BREAK  bypass wording in product code: app/src/{rel}:{n}")
    if starts != START_SITES:
        bad = True
        print("BREAK  the places that start an engine changed:", sorted(starts ^ START_SITES))

    try:
        have = subprocess.run(["cargo", "kani", "--version"], capture_output=True, text=True).stdout
    except FileNotFoundError:
        have = ""
    if KANI not in have:
        print(f"Kani {KANI} is needed: cargo install --locked kani-verifier --version {KANI} && cargo kani setup")
        return 1
    env = dict(os.environ, CARGO_TARGET_DIR=str(APP / "target" / "verify-engine-flags"))
    run = subprocess.run(["cargo", "kani", "-j", "4", "--output-format", "terse"],
                         cwd=HERE / "proof", env=env, capture_output=True, text=True)
    log = run.stdout + run.stderr
    logfile = APP / "target" / "verify-engine-flags" / "last-run.log"
    logfile.parent.mkdir(parents=True, exist_ok=True)
    logfile.write_text(log)

    want = set(re.findall(r"#\[kani::proof\][^{]*?fn (\w+)", (HERE / "proof/src/proofs.rs").read_text(), re.S))
    failed = {h.split("::")[-1] for h in re.findall(r"Verification failed for - (\S+)", log)}
    m = re.search(r"Complete - (\d+) successfully verified harnesses, (\d+) failures, (\d+) total", log)
    if not m or int(m[3]) != len(want) or int(m[2]) != len(failed):
        print(f"BREAK  the proofs did not run to the end. See {logfile}")
        print("\n".join(l for l in log.splitlines() if l.startswith("error"))[:2000])
        return 1

    known = set((HERE / "known-findings.txt").read_text().split())
    for h in sorted(want):
        state = "proved" if h not in failed else "FINDING (known, still open)" if h in known else "BREAK"
        print(f"{state:28} {h}")
    fixed = known - failed
    if fixed:
        print("Fixed: take these out of known-findings.txt:", *sorted(fixed))
    if failed - known:
        bad = True
        print(f"Details: {logfile}")
    return 1 if bad else 2 if failed else 0


sys.exit(main())
