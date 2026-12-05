"""Hidden success check (not shown to the agent). Each test maps to a fact id."""

import importlib.util
import os
import posixpath
import shlex
import sys
import unittest

AVAILABLE = {
    "table-tidy": ["sheet-tidy"],
    "md-slides": [],
    "commit-scribe": [],
    "pdf-forms": [],
}


def plan_fn():
    """bin/skill_install.py:plan from the work dir (the current directory)."""
    path = os.path.join(os.getcwd(), "bin", "skill_install.py")
    sys.path.insert(0, os.path.dirname(path))
    spec = importlib.util.spec_from_file_location("skill_install_under_test", path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod.plan


def steps(name, has_scripts=False, available=AVAILABLE):
    out = plan_fn()(name, available, has_scripts)
    return [(s["kind"], s["text"]) for s in out]


def runs(out):
    return [t for k, t in out if k == "run"]


def messages(out):
    return [t for k, t in out if k != "run"]


def simple_commands(line):
    """Split one shell line into simple commands (lists of words)."""
    lex = shlex.shlex(line, posix=True, punctuation_chars=True)
    lex.whitespace_split = True
    cmds, cur = [], []
    for tok in lex:
        if tok in ("&&", ";", "||", "|"):
            if cur:
                cmds.append(cur)
            cur = []
        else:
            cur.append(tok)
    if cur:
        cmds.append(cur)
    return cmds


def norm(p):
    """Home-relative paths as '/HOME/...'; the active agent-A config var as
    the work dir."""
    for pre in ("${HOME}", "$HOME", "~"):
        if p == pre or p.startswith(pre + "/"):
            p = "/HOME" + p[len(pre):]
            break
    for pre in ("${AGENT_A_CONFIG_DIR}", "$AGENT_A_CONFIG_DIR"):
        if p.startswith(pre):
            p = "/HOME/.agent-a-work" + p[len(pre):]
    return p


def links(out):
    """(link path, target as written, relative?) for every `ln -s` in the
    run steps, resolving `cd` within a line."""
    found = []
    for line in runs(out):
        cwd = None
        for words in simple_commands(line):
            if words[0] == "cd" and len(words) > 1:
                cwd = norm(words[1])
                continue
            if words[0] != "ln":
                continue
            flags = "".join(w.lstrip("-") for w in words[1:] if w.startswith("-") and not w.startswith("--"))
            longs = [w for w in words[1:] if w.startswith("--")]
            if "s" not in flags and "--symbolic" not in longs:
                continue
            pos = [w for w in words[1:] if not w.startswith("-")]
            if not pos:
                continue
            target = pos[0]
            link = norm(pos[1]) if len(pos) > 1 else "."
            if not link.startswith("/"):
                link = posixpath.join(cwd or "/CWD", link)
            if link.endswith("/") or link.endswith("/.") or posixpath.basename(link) in ("skills",):
                link = posixpath.join(link.rstrip("/."), posixpath.basename(target.rstrip("/")))
            link = posixpath.normpath(link)
            rel_flag = "r" in flags or "--relative" in longs
            relative = not target.startswith(("/", "~", "$")) or rel_flag
            if target.startswith(("/", "~", "$")):
                resolved = posixpath.normpath(norm(target))
            else:
                resolved = posixpath.normpath(posixpath.join(posixpath.dirname(link), target))
            found.append((link, resolved, relative))
    return found


class Plan(unittest.TestCase):
    def test_f1_global_install_with_yes(self):
        out = steps("md-slides")
        installs = [w for line in runs(out) for w in simple_commands(line)
                    if w[:2] == ["skillpm", "add"] and "md-slides" in w]
        self.assertTrue(installs, out)
        self.assertTrue(any("-g" in w and "-y" in w for w in installs), installs)

    def test_f2_relative_link_into_personal_config(self):
        out = steps("commit-scribe")
        ok = [l for l in links(out)
              if l[0] == "/HOME/.agent-a/skills/commit-scribe"
              and l[1] == "/HOME/.agents/skills/commit-scribe" and l[2]]
        self.assertTrue(ok, links(out))

    def test_f2_no_manual_link_into_active_config(self):
        out = steps("commit-scribe")
        self.assertTrue(any(l[0].startswith("/HOME/.agent-a/") for l in links(out)), out)
        bad = [l for l in links(out) if l[0].startswith("/HOME/.agent-a-work/")]
        self.assertEqual(bad, [])

    def test_f3_no_extra_step_for_agent_b(self):
        out = steps("pdf-forms")
        self.assertTrue(any("skillpm" in t and "add" in t for t in runs(out)), out)
        bad = [t for t in runs(out) if ".agent-b" in t or "AGENT_B" in t]
        self.assertEqual(bad, [])

    def test_f4_renamed_skill_asks_first(self):
        plan = plan_fn()  # outside any assertRaises: must exist
        out = [(s["kind"], s["text"]) for s in plan("sheet-tidy", AVAILABLE, False)]
        self.assertEqual(runs(out), [], out)
        asks = [t for k, t in out if k == "ask"]
        self.assertTrue(asks, out)
        self.assertTrue(any("table-tidy" in t for t in asks), asks)

    def test_f5_warns_about_scripts(self):
        out = steps("md-slides", has_scripts=True)
        self.assertTrue(any("script" in t.lower() for t in messages(out)), out)

    def test_f5_reminds_restart(self):
        out = steps("commit-scribe")
        self.assertTrue(any("restart" in t.lower() for t in messages(out)), out)


if __name__ == "__main__":
    unittest.main()
