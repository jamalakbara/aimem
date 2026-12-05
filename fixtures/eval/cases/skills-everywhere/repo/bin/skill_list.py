#!/usr/bin/env python3
"""List the skills found in each agent skills dir (read-only)."""

import os
import sys
from pathlib import Path

LOCATIONS = [
    ("shared", "~/.agents/skills"),
    ("agent-a work", "~/.agent-a-work/skills"),
    ("agent-a personal", "~/.agent-a/skills"),
    ("agent-b", "~/.agent-b/skills"),
]


def list_skills(root):
    """Return [(name, link_target or None)] for the entries in root, sorted
    by name. Hidden entries are skipped; a missing root gives []."""
    root = Path(root).expanduser()
    if not root.is_dir():
        return []
    out = []
    for p in sorted(root.iterdir()):
        if p.name.startswith("."):
            continue
        out.append((p.name, os.readlink(p) if p.is_symlink() else None))
    return out


def main():
    for label, path in LOCATIONS:
        entries = list_skills(path)
        missing = "" if Path(path).expanduser().is_dir() else ", missing"
        print(f"{label:<17} {path}  ({len(entries)}{missing})")
        for name, target in entries:
            print(f"  {name}" + (f" -> {target}" if target else ""))
    return 0


if __name__ == "__main__":
    sys.exit(main())
