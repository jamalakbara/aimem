#!/usr/bin/env python3
"""Re-runs the hook behaviour checks of docs/16 Q16 against the installed
Claude Code or Codex and prints PASS / FAIL / INCONCLUSIVE per scenario
(results and their limits: docs/06 §5.1).

    scripts/hook-probe/run.py {claude,codex} [--slow] [--only NAME ...] [--keep]

COST: every scenario is one headless agent run (`claude -p --model haiku`,
`codex exec` with low reasoning). The default set is 10 runs, 11 with
--slow. This uses the agent subscription quota, not the eval API budget,
but it still runs agents: ask the product owner first (AGENTS.md).

Test hooks are passed for each run only (Claude: `--settings`; Codex:
`-c hooks.*`), so no agent config file is changed. CAVEAT for Codex:
`--dangerously-bypass-hook-trust` is needed because Codex skips untrusted
hooks, and it applies to the whole invocation, so any other hook enabled
in your Codex user, system, or plugin config also runs untrusted. Check
`codex` config for other hooks before running.

The agents still save their own session transcripts as usual. The probe
records only hook input field names and timings in a temp dir, removed at
exit unless --keep. Model answers are compared against the expected
synthetic answer, never printed.
"""

import argparse
import json
import os
import pathlib
import shlex
import shutil
import subprocess
import sys
import tempfile
import time

HERE = pathlib.Path(__file__).resolve().parent
PROBE = HERE / "probe.py"
CODE_Q = (
    "Is there a project codeword anywhere in your context? "
    "If yes reply with only the codeword, else reply NONE."
)
DONE = "Reply with just: done"
ALL_EVENTS = ["SessionStart", "UserPromptSubmit", "PreToolUse", "PostToolUse", "Stop", "SessionEnd"]


def hook(event, mode="ok", arg="", timeout=None):
    return {"event": event, "mode": mode, "arg": arg, "timeout": timeout}


# name -> (prompt, hooks, extra env, expected answer, slow)
SCENARIOS = {
    "events": ("Run the shell command: echo hi. Then reply with just: done",
               [hook(e) for e in ALL_EVENTS], {}, "done", False),
    "blocks": (DONE, [hook("SessionStart", "sleep", "5", 30), hook("UserPromptSubmit")], {}, "done", False),
    "timeout": (DONE, [hook("SessionStart", "sleep", "10", 2), hook("UserPromptSubmit")], {}, "done", False),
    "fail": (DONE, [hook("SessionStart", "fail"), hook("UserPromptSubmit", "fail")], {}, "done", False),
    "ctx-none": (CODE_Q, [hook("Stop")], {}, "NONE", False),
    "ctx-start-json": (CODE_Q, [hook("SessionStart", "ctxjson", "Project codeword is MARLIN-23")], {}, "MARLIN-23", False),
    "ctx-start-text": (CODE_Q, [hook("SessionStart", "ctx", "Project codeword is BADGER-77")], {}, "BADGER-77", False),
    "ctx-prompt-json": (CODE_Q, [hook("UserPromptSubmit", "ctxjson", "Project codeword is HERON-41")], {}, "HERON-41", False),
    "ctx-prompt-text": (CODE_Q, [hook("UserPromptSubmit", "ctx", "Project codeword is OTTER-58")], {}, "OTTER-58", False),
    "env": (DONE, [hook("SessionStart")], {"AIMEM_INTERNAL": "1"}, "done", False),
    "default-timeout": (DONE, [hook("SessionStart", "sleep", "90"), hook("UserPromptSubmit")], {}, "done", True),
}


def hook_command(agent, h):
    return shlex.join([sys.executable, str(PROBE), agent, h["event"], h["mode"], h["arg"]])


def claude_cmd(hooks, prompt):
    cfg = {}
    for h in hooks:
        entry = {"type": "command", "command": hook_command("claude", h)}
        if h["timeout"]:
            entry["timeout"] = h["timeout"]
        cfg.setdefault(h["event"], []).append({"hooks": [entry]})
    return ["claude", "-p", "--model", "haiku", "--settings", json.dumps({"hooks": cfg}), "--", prompt]


def toml_str(s):
    # A JSON string with only ASCII escapes is a valid TOML basic string.
    return json.dumps(s, ensure_ascii=True)


def codex_cmd(hooks, prompt):
    by = {}
    for h in hooks:
        entry = f"type={toml_str('command')},command={toml_str(hook_command('codex', h))}"
        if h["timeout"]:
            entry += f",timeout={int(h['timeout'])}"
        by.setdefault(h["event"], []).append("{hooks=[{" + entry + "}]}")
    args = ["codex", "exec", "--dangerously-bypass-hook-trust", "--skip-git-repo-check",
            "-c", 'model_reasoning_effort="low"']
    for event, groups in by.items():
        args += ["-c", f"hooks.{event}=[{','.join(groups)}]"]
    return args + ["--", prompt]


def load_records(logdir):
    """{hook id: {"event", "start", "end", "keys", "internal"}}; malformed lines are counted."""
    hooks, bad = {}, 0
    path = logdir / "events.jsonl"
    if not path.exists():
        return hooks, bad
    for line in path.read_text().splitlines():
        try:
            r = json.loads(line)
            h = hooks.setdefault(r["id"], {"event": r["event"], "start": None, "end": None,
                                          "keys": None, "internal": None})
            if r["kind"] == "START":
                h["start"], h["internal"] = r["t"], r.get("internal")
            elif r["kind"] == "END":
                h["end"] = r["t"]
            elif r["kind"] == "INPUT":
                h["keys"] = r["keys"]
        except (json.JSONDecodeError, KeyError, TypeError):
            bad += 1
    return hooks, bad


def first(hooks, event):
    found = sorted((h for h in hooks.values() if h["event"] == event and h["start"]),
                   key=lambda h: h["start"])
    return found[0] if found else None


def judge(name, rc, answer_ok, hooks, bad):
    """(verdict, detail lines). Verdicts restate the docs/06 §5.1 claim."""
    if rc != 0:
        return "FAIL", [f"agent exit code {rc}"]
    if bad:
        return "INCONCLUSIVE", [f"{bad} malformed log lines"]
    ss, ups = first(hooks, "SessionStart"), first(hooks, "UserPromptSubmit")
    detail = []
    if name == "events":
        fired = [e for e in ALL_EVENTS if first(hooks, e)]
        missing = [e for e in ALL_EVENTS if e not in fired]
        for e in fired:
            detail.append(f"{e} input fields: {', '.join(first(hooks, e)['keys'] or ['<not a JSON object>'])}")
        if missing:
            return "FAIL", [f"not fired: {', '.join(missing)}"] + detail
        return ("PASS" if answer_ok else "FAIL"), detail
    if name in ("blocks", "timeout", "default-timeout"):
        if not ss or not ups:
            return "INCONCLUSIVE", ["SessionStart or UserPromptSubmit did not fire"]
        wait = ups["start"] - ss["start"]
        if ss["end"] is None:
            detail.append(f"SessionStart killed (START without END); UserPromptSubmit began {wait:.2f}s after its START")
            killed_ok = name == "timeout"
        else:
            detail.append(f"SessionStart completed in {ss['end'] - ss['start']:.2f}s; "
                          f"UserPromptSubmit began {ups['start'] - ss['end']:.2f}s after it ended")
            killed_ok = name != "timeout" and ups["start"] >= ss["end"]
        return ("PASS" if killed_ok and answer_ok else "FAIL"), detail
    if name == "fail":
        return ("PASS" if ss and ups and answer_ok else "FAIL"), detail
    if name == "env":
        seen = ss["internal"] if ss else None
        return ("PASS" if seen == "1" and answer_ok else "FAIL"), [f"hook saw AIMEM_INTERNAL={seen}"]
    return ("PASS" if answer_ok else "FAIL"), detail  # ctx-*


def run(agent, name, root):
    prompt, hooks, env_extra, expected, _ = SCENARIOS[name]
    logdir = root / name
    logdir.mkdir()
    env = dict(os.environ, PROBE_LOG=str(logdir), **env_extra)
    env.pop("PROBE_RAW", None)
    cmd = (claude_cmd if agent == "claude" else codex_cmd)(hooks, prompt)
    t0 = time.time()
    try:
        p = subprocess.run(cmd, cwd=root / "work", env=env, stdin=subprocess.DEVNULL,
                           capture_output=True, text=True, timeout=300)
        rc, out = p.returncode, p.stdout
    except subprocess.TimeoutExpired:
        rc, out = "timeout", ""
    wall = time.time() - t0
    lines = out.strip().splitlines()
    answer_ok = bool(lines) and lines[-1].strip().strip(".").lower() == expected.lower()
    records, bad = load_records(logdir)
    verdict, detail = judge(name, rc, answer_ok, records, bad)
    if not answer_ok and rc == 0:
        detail.append(f"answer did not match expected {expected!r}")
    print(f"{verdict:12} {name:16} wall={wall:5.1f}s", flush=True)
    for d in detail:
        print(f"  {d}", flush=True)
    return verdict


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("agent", choices=["claude", "codex"])
    ap.add_argument("--slow", action="store_true", help="include default-timeout (90 s)")
    ap.add_argument("--only", nargs="+", choices=sorted(SCENARIOS), metavar="NAME",
                    help=f"run only these scenarios: {', '.join(SCENARIOS)}")
    ap.add_argument("--keep", action="store_true", help="keep the temp log dir")
    a = ap.parse_args()
    names = a.only or [n for n, s in SCENARIOS.items() if a.slow or not s[4]]
    if any(SCENARIOS[n][4] for n in names) and not a.slow:
        ap.error("default-timeout is slow (90 s); pass --slow as well")
    if not shutil.which(a.agent):
        sys.exit(f"{a.agent} not found on PATH")
    root = pathlib.Path(tempfile.mkdtemp(prefix=f"aimem-hook-probe-{a.agent}-"))
    verdicts = []
    try:
        (root / "work").mkdir()
        ver = subprocess.run([a.agent, "--version"], capture_output=True, text=True).stdout.strip()
        print(f"{ver}: {len(names)} headless runs")
        for name in names:
            verdicts.append(run(a.agent, name, root))
    finally:
        if a.keep:
            print(f"logs kept in {root}")
        else:
            try:
                shutil.rmtree(root)
            except OSError as e:
                print(f"warning: could not remove {root}: {e}", file=sys.stderr)
    sys.exit(0 if verdicts and all(v == "PASS" for v in verdicts) else 1)


if __name__ == "__main__":
    main()
