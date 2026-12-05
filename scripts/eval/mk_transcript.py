#!/usr/bin/env python3
"""Turns a compact synthetic dialogue into a Claude Code 2.1.335-style JSONL
transcript (the shape read by aimem-adapters::claude_code, docs/06 §3.1).

    scripts/eval/mk_transcript.py fixtures/eval/cases/*/transcripts/*.dialogue.json

Writes `<name>.jsonl` next to each `<name>.dialogue.json`. Output is
deterministic (ids and timestamps derive from the session number and line
index), so regenerating gives the same bytes.

Dialogue format: {"session": N, "cwd": "/work/x", "start": "2026-..Z",
"turns": [...]} where a turn is one of
  {"u": "user text"}
  {"a": "assistant text", "think": "optional thinking"}
  {"tool": "Bash", "input": {...}, "result": "output", "error": false}
"""

import datetime as dt
import json
import pathlib
import sys

VERSION = "2.1.335"


def make(dialogue):
    n = dialogue["session"]
    sid = f"00000000-0000-4000-8000-{n:012d}"
    t0 = dt.datetime.fromisoformat(dialogue["start"].replace("Z", "+00:00"))
    lines, parent, k = [], None, 0

    def emit(kind, message, **extra):
        nonlocal parent, k
        k += 1
        uid = f"00000000-0000-4{n:03d}-9000-{k:012d}"
        ts = (t0 + dt.timedelta(seconds=7 * k)).strftime("%Y-%m-%dT%H:%M:%S.000Z")
        entry = {"parentUuid": parent, "isSidechain": False, "userType": "external",
                 "cwd": dialogue["cwd"], "sessionId": sid, "version": VERSION,
                 "gitBranch": "main", "uuid": uid, "timestamp": ts, "type": kind,
                 "message": message}
        entry.update(extra)
        lines.append(entry)
        parent = uid

    def assistant(content):
        emit("assistant", {"id": f"msg_{n:03d}{k + 1:05d}", "type": "message", "role": "assistant",
                           "model": "example-model", "content": content, "stop_reason": None,
                           "usage": {"input_tokens": 1, "output_tokens": 1}},
             requestId=f"req_{n:03d}{k + 1:05d}")

    for turn in dialogue["turns"]:
        if "u" in turn:
            emit("user", {"role": "user", "content": turn["u"]})
        elif "a" in turn:
            if turn.get("think"):
                assistant([{"type": "thinking", "thinking": turn["think"], "signature": "c2ln"}])
            assistant([{"type": "text", "text": turn["a"]}])
        elif "tool" in turn:
            call = f"toolu_{n:03d}{k + 1:05d}"
            assistant([{"type": "tool_use", "id": call, "name": turn["tool"], "input": turn["input"]}])
            emit("user", {"role": "user", "content": [
                {"type": "tool_result", "tool_use_id": call, "content": turn["result"],
                 "is_error": bool(turn.get("error"))}]})
        else:
            raise ValueError(f"unknown turn: {turn}")
    return "".join(json.dumps(e, ensure_ascii=False) + "\n" for e in lines)


def main():
    for arg in sys.argv[1:]:
        src = pathlib.Path(arg)
        out = src.with_name(src.name.replace(".dialogue.json", ".jsonl"))
        out.write_text(make(json.loads(src.read_text())))
        print(f"wrote {out}")


if __name__ == "__main__":
    main()
