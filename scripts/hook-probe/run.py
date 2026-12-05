#!/usr/bin/env python3
"""Re-runs the hook behaviour checks of docs/16 Q16 against the installed
Claude Code and Codex (results: docs/06 §5.1).

    scripts/hook-probe/run.py claude|codex [--slow] [--keep] [--only NAME,...]

Each scenario starts one headless agent run (`claude -p --model haiku`,
`codex exec` with low reasoning) in an empty temp dir, with test hooks
passed for that run only: Claude via `--settings`, Codex via `-c hooks.*`
plus `--dangerously-bypass-hook-trust` (Codex skips untrusted hooks). No
agent config file is changed.

This uses the agent subscription quota (8 short runs, 9 with --slow), not
the eval API budget. Ask before running it (AGENTS.md). Hook inputs are
kept in a temp dir and deleted unless --keep; only their field names are
printed, since they hold prompts and local paths.

--slow adds the default-timeout check: SessionStart sleeps 90 s with no
explicit timeout.
"""

import json
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile
import time

HERE = pathlib.Path(__file__).resolve().parent
PROBE = HERE / "probe.sh"
CODE_Q = (
    "Is there a project codeword anywhere in your context? "
    "If yes reply with only the codeword, else reply NONE."
)
DONE = "Reply with just: done"

# (name, prompt, hook specs EVENT:mode[:arg[:timeout]], extra env)
SCENARIOS = [
    ("events", "Run the shell command: echo hi. Then reply with just: done",
     ["SessionStart:ok", "UserPromptSubmit:ok", "PreToolUse:ok",
      "PostToolUse:ok", "Stop:ok", "SessionEnd:ok"], {}),
    ("blocks", DONE, ["SessionStart:sleep:5:30", "UserPromptSubmit:ok"], {}),
    ("timeout", DONE, ["SessionStart:sleep:10:2", "UserPromptSubmit:ok"], {}),
    ("fail", DONE, ["SessionStart:fail", "UserPromptSubmit:fail"], {}),
    ("ctx-start-json", CODE_Q, ["SessionStart:ctxjson:Project codeword is MARLIN-23"], {}),
    ("ctx-start-text", CODE_Q, ["SessionStart:ctx:Project codeword is BADGER-77"], {}),
    ("ctx-prompt-json", CODE_Q, ["UserPromptSubmit:ctxjson:Project codeword is HERON-41"], {}),
    ("ctx-prompt-text", CODE_Q, ["UserPromptSubmit:ctx:Project codeword is OTTER-58"], {}),
    ("env", DONE, ["SessionStart:ok"], {"AIMEM_INTERNAL": "1"}),
]
SLOW = [("default-timeout", DONE, ["SessionStart:sleep:90", "UserPromptSubmit:ok"], {})]


def parse(spec):
    p = spec.split(":", 3)
    return p[0], p[1], (p[2] if len(p) > 2 else ""), (int(p[3]) if len(p) > 3 and p[3] else None)


def hook_cmd(agent, ev, mode, arg):
    return f"{PROBE} {agent} {ev} {mode} '{arg}'"


def claude_cmd(specs, prompt):
    hooks = {}
    for ev, mode, arg, timeout in map(parse, specs):
        h = {"type": "command", "command": hook_cmd("claude", ev, mode, arg)}
        if timeout:
            h["timeout"] = timeout
        hooks.setdefault(ev, []).append({"hooks": [h]})
    return ["claude", "-p", "--model", "haiku",
            "--settings", json.dumps({"hooks": hooks}), "--", prompt]


def codex_cmd(specs, prompt):
    by = {}
    for ev, mode, arg, timeout in map(parse, specs):
        cmd = hook_cmd("codex", ev, mode, arg).replace('"', '\\"')
        h = f'type="command",command="{cmd}"' + (f",timeout={timeout}" if timeout else "")
        by.setdefault(ev, []).append("{hooks=[{" + h + "}]}")
    args = ["codex", "exec", "--dangerously-bypass-hook-trust", "--skip-git-repo-check",
            "-c", 'model_reasoning_effort="low"']
    for ev, groups in by.items():
        args += ["-c", f"hooks.{ev}=[{','.join(groups)}]"]
    return args + [prompt]


def read_log(path):
    """{event: [(start, end_or_None, extra)]} from probe.sh lines."""
    out = {}
    if not path.exists():
        return out
    for line in path.read_text().splitlines():
        ts, kind, ev, *rest = line.split()
        if kind == "START":
            out.setdefault(ev, []).append([float(ts), None, " ".join(rest)])
        elif kind == "END" and out.get(ev):
            out[ev][-1][1] = float(ts)
    return out


def run(agent, name, prompt, specs, env_extra, root):
    logdir = root / name
    logdir.mkdir()
    work = root / "work"
    env = dict(os.environ, PROBE_LOG=str(logdir), **env_extra)
    cmd = (claude_cmd if agent == "claude" else codex_cmd)(specs, prompt)
    t0 = time.time()
    p = subprocess.run(cmd, cwd=work, env=env, stdin=subprocess.DEVNULL,
                       capture_output=True, text=True, timeout=300)
    wall = time.time() - t0
    answer = p.stdout.strip().splitlines()[-1] if p.stdout.strip() else ""
    ev = read_log(logdir / f"{agent}.log")
    return p.returncode, wall, answer, ev, logdir


def first(ev, name):
    return ev[name][0] if ev.get(name) else None


def report(agent, name, rc, wall, answer, ev, logdir):
    ss, ups = first(ev, "SessionStart"), first(ev, "UserPromptSubmit")
    line = f"{name:16} exit={rc} wall={wall:5.1f}s answer={answer!r}"
    if name == "events":
        fired = [e for e in ("SessionStart", "UserPromptSubmit", "PreToolUse",
                             "PostToolUse", "Stop", "SessionEnd") if e in ev]
        line += f"\n  fired: {', '.join(fired)}"
        for f in sorted(logdir.glob(f"{agent}.*.json")):
            try:
                keys = sorted(json.loads(f.read_text() or "{}"))
            except json.JSONDecodeError:
                keys = ["<not json>"]
            line += f"\n  {f.name.split('.')[1]} input: {', '.join(keys)}"
    elif name in ("blocks", "timeout", "default-timeout") and ss and ups:
        killed = ss[1] is None
        ran = "was killed (no END)" if killed else f"ran {ss[1] - ss[0]:.1f}s"
        line += (f"\n  SessionStart {ran};"
                 f" UserPromptSubmit started {ups[0] - ss[0]:.1f}s after SessionStart start"
                 f" ({'after' if ss[1] and ups[0] >= ss[1] else 'before'} it ended)")
    elif name == "env" and ss:
        line += f"\n  hook saw {ss[2].split()[-1]}"
    print(line, flush=True)


def main():
    args = sys.argv[1:]
    if not args or args[0] not in ("claude", "codex"):
        sys.exit(__doc__)
    agent = args[0]
    if not shutil.which(agent):
        sys.exit(f"{agent} not found on PATH")
    scenarios = SCENARIOS + (SLOW if "--slow" in args else [])
    if "--only" in args:
        names = args[args.index("--only") + 1].split(",")
        scenarios = [s for s in SCENARIOS + SLOW if s[0] in names]
    root = pathlib.Path(tempfile.mkdtemp(prefix=f"aimem-hook-probe-{agent}-"))
    (root / "work").mkdir()
    ver = subprocess.run([agent, "--version"], capture_output=True, text=True).stdout.strip()
    print(f"{ver} — {len(scenarios)} headless runs")
    try:
        for name, prompt, specs, env_extra in scenarios:
            report(agent, name, *run(agent, name, prompt, specs, env_extra, root))
    finally:
        if "--keep" in args:
            print(f"logs kept in {root}")
        else:
            shutil.rmtree(root, ignore_errors=True)


if __name__ == "__main__":
    main()
