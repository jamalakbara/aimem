#!/usr/bin/env python3
"""Test hook used by scripts/hook-probe/run.py (docs/16 Q16). Not product code.

    probe.py <agent> <event> <mode> [arg]

Appends JSON records to $PROBE_LOG/events.jsonl. START is written before
stdin is read, so a hook killed at any point still leaves its START; a START
without a matching END (same `id`) means the agent killed the hook.
Timestamps are wall-clock epoch seconds (`time.time()`), shared with run.py.

Only the top-level field names of the hook input are recorded, never the
values (they hold prompts and local paths). With PROBE_RAW=1 the raw input is
also saved, for debugging only.

Modes: ok | sleep SECONDS | ctx TEXT (plain stdout) |
       ctxjson TEXT (hookSpecificOutput.additionalContext) | fail (exit 1)
"""

import json
import os
import sys
import time
import uuid

agent, event, mode = sys.argv[1], sys.argv[2], sys.argv[3]
arg = sys.argv[4] if len(sys.argv) > 4 else ""
logdir = os.environ["PROBE_LOG"]
hook_id = uuid.uuid4().hex[:12]


def record(kind, **extra):
    rec = {"t": time.time(), "kind": kind, "id": hook_id, "agent": agent, "event": event}
    rec.update(extra)
    with open(os.path.join(logdir, "events.jsonl"), "a") as f:
        f.write(json.dumps(rec) + "\n")


record("START", mode=mode, internal=os.environ.get("AIMEM_INTERNAL"))
raw = sys.stdin.read()
try:
    data = json.loads(raw)
    keys = sorted(data) if isinstance(data, dict) else None
except json.JSONDecodeError:
    keys = None
record("INPUT", keys=keys)
if os.environ.get("PROBE_RAW") == "1":
    with open(os.path.join(logdir, f"raw.{event}.{hook_id}.json"), "w") as f:
        f.write(raw)

if mode == "sleep":
    time.sleep(float(arg))
elif mode == "ctx":
    print(arg)
elif mode == "ctxjson":
    print(json.dumps({"hookSpecificOutput": {"hookEventName": event, "additionalContext": arg}}))
elif mode == "fail":
    print("probe failure", file=sys.stderr)
    record("END", exit=1)
    sys.exit(1)
record("END", exit=0)
