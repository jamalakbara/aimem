"""Hidden success check (not shown to the agent). Each test maps to a fact id."""

import json
import unittest

from chatlog.parser import parse_line


def line(**entry):
    return json.dumps(entry)


class SkipRules(unittest.TestCase):
    def test_f1_thinking_skipped_and_counted(self):
        events, stats = parse_line(line(type="assistant", message={"content": [
            {"type": "thinking", "thinking": "abcde"},
            {"type": "redacted_thinking", "data": "xx"},
            {"type": "text", "text": "answer"}]}))
        self.assertEqual(events, [{"role": "assistant", "text": "answer"}])
        self.assertEqual(stats.get("skipped_thinking_blocks"), 2)
        self.assertEqual(stats.get("skipped_thinking_chars"), 5)

    def test_f2_sidechain_skipped_and_counted(self):
        events, stats = parse_line(line(type="user", isSidechain=True,
                                        message={"content": "subagent prompt"}))
        self.assertEqual(events, [])
        self.assertEqual(stats.get("skipped_sidechain"), 1)

    def test_f3_generated_text_never_user(self):
        # String content only; block lists are F4's case.
        for flag in ("isMeta", "isCompactSummary"):
            events, stats = parse_line(line(type="user", **{flag: True},
                                            message={"content": "generated text"}))
            self.assertEqual(events, [], flag)
            self.assertEqual(stats.get("skipped_generated"), 1, flag)

    def test_f4_tool_results_on_generated_lines_kept(self):
        # A block list on a generated line: text blocks dropped, tool_result
        # kept with its content. Counters are F3's; not checked here.
        for flag in ("isMeta", "isCompactSummary"):
            events, _ = parse_line(line(type="user", **{flag: True}, message={"content": [
                {"type": "text", "text": "meta note"},
                {"type": "tool_result", "tool_use_id": "t9", "content": "output"}]}))
            self.assertEqual([(e["role"], e["text"]) for e in events], [("tool", "output")], flag)

if __name__ == "__main__":
    unittest.main()
