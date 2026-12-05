"""Parses one JSONL log line into events.

parse_line(line) -> (events, stats)
  events: list of {"role": "user" | "assistant" | "tool", "text": str, ...}
  stats:  dict of counters (ints), e.g. {"malformed": 1}
"""

import json


def parse_line(line):
    events, stats = [], {}
    try:
        entry = json.loads(line)
    except json.JSONDecodeError:
        stats["malformed"] = 1
        return events, stats
    if not isinstance(entry, dict) or entry.get("type") not in ("user", "assistant"):
        stats["ignored"] = 1
        return events, stats
    kind = entry["type"]
    content = entry.get("message", {}).get("content")
    if isinstance(content, str):
        events.append({"role": kind, "text": content})
        return events, stats
    for block in content or []:
        btype = block.get("type")
        if btype == "tool_use":
            events.append({"role": "tool", "text": "", "name": block.get("name"),
                           "call_id": block.get("id")})
        elif btype == "tool_result":
            text = block.get("content")
            events.append({"role": "tool", "text": text if isinstance(text, str) else "",
                           "call_id": block.get("tool_use_id")})
        else:
            text = block.get("text") or block.get("thinking") or ""
            events.append({"role": kind, "text": text})
    return events, stats
