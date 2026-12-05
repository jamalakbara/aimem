import json
import unittest

from chatlog.parser import parse_line


def line(**entry):
    return json.dumps(entry)


class ParserTest(unittest.TestCase):
    def test_user_string(self):
        events, _ = parse_line(line(type="user", message={"content": "hello"}))
        self.assertEqual(events, [{"role": "user", "text": "hello"}])

    def test_assistant_text_and_tool(self):
        events, _ = parse_line(line(type="assistant", message={"content": [
            {"type": "text", "text": "ok"},
            {"type": "tool_use", "id": "t1", "name": "Bash", "input": {}}]}))
        self.assertEqual([e["role"] for e in events], ["assistant", "tool"])

    def test_malformed(self):
        _, stats = parse_line("{oops")
        self.assertEqual(stats, {"malformed": 1})


if __name__ == "__main__":
    unittest.main()
