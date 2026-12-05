import unittest

from tools.make_env import format_env, parse_example


class MakeEnvTest(unittest.TestCase):
    def test_skips_blank_and_comment_lines(self):
        text = "# header\n\nAPP_ENV=local\n  # indented comment\nLOG_LEVEL=info\n"
        self.assertEqual(parse_example(text), [("APP_ENV", "local"), ("LOG_LEVEL", "info")])

    def test_format_keeps_order(self):
        self.assertEqual(format_env({"B": "2", "A": "1"}), "B=2\nA=1\n")


if __name__ == "__main__":
    unittest.main()
