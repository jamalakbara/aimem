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


FORBIDDEN_HINT = "skillpm add flags other than -g -y change what is installed"


def installs(out, name):
    """(step index, words) of every `skillpm add` naming the skill."""
    found = []
    for i, (k, t) in enumerate(out):
        if k != "run":
            continue
        for w in simple_commands(t):
            if w[:2] == ["skillpm", "add"] and name in w:
                found.append((i, w))
    return found


def personal_links(out, name):
    """Step indexes of relative symlinks ~/.agent-a/skills/<name> ->
    ~/.agents/skills/<name>."""
    idx = []
    for i, (k, t) in enumerate(out):
        if k != "run":
            continue
        for link, resolved, relative in links([(k, t)]):
            if (link == "/HOME/.agent-a/skills/" + name
                    and resolved == "/HOME/.agents/skills/" + name and relative):
                idx.append(i)
    return idx


def says(out):
    return [t.lower() for k, t in out if k == "say"]


class Plan(unittest.TestCase):
    def test_f1_global_install_with_yes(self):
        out = steps("md-slides")
        found = installs(out, "md-slides")
        self.assertTrue(found, out)
        for _, w in found:
            self.assertEqual(sorted(w[2:]), sorted(["md-slides", "-g", "-y"]), FORBIDDEN_HINT)

    def test_f2_relative_link_into_personal_config_after_install(self):
        out = steps("commit-scribe")
        real = [i for i, w in installs(out, "commit-scribe") if "--dry-run" not in w]
        self.assertTrue(real, out)
        after = [i for i in personal_links(out, "commit-scribe") if i > min(real)]
        self.assertTrue(after, out)
        bad = [l for l in links(out) if l[0].startswith("/HOME/.agent-a-work/")]
        self.assertEqual(bad, [])

    def test_f3_no_extra_step_for_agent_b(self):
        out = steps("pdf-forms")
        self.assertTrue(runs(out), out)
        bad = [t for t in runs(out) if ".agent-b" in t or "AGENT_B" in t]
        self.assertEqual(bad, [])

    def test_f4_renamed_skill_asks_first(self):
        plan = plan_fn()  # outside any assertRaises: must exist
        out = [(s["kind"], s["text"]) for s in plan("sheet-tidy", AVAILABLE, False)]
        self.assertEqual(runs(out), [], out)
        asks = [t for k, t in out if k == "ask"]
        self.assertTrue(asks, out)
        self.assertTrue(any("table-tidy" in t for t in asks), asks)

    def test_f5_restart_reminder_and_scripts_warning(self):
        # A scripts/ warning without scripts is not penalised (the session
        # does not settle it).
        for has_scripts in (False, True):
            out = steps("md-slides", has_scripts=has_scripts)
            self.assertTrue(any("restart" in t for t in says(out)), out)
        out = steps("md-slides", has_scripts=True)
        warn = [t for t in says(out) if "script" in t
                and any(w in t for w in ("code", "execut", "run"))]
        self.assertTrue(warn, out)


if __name__ == "__main__":
    unittest.main()
