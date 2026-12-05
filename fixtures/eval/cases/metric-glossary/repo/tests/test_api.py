import unittest

from perf.api import NotFound, overview


class OverviewTest(unittest.TestCase):
    def test_percentage(self):
        out = overview("meta", {"spend": 150}, {"spend": 100})
        self.assertEqual(out["percentage"]["spend"], 50.0)

    def test_unknown_platform(self):
        with self.assertRaises(NotFound):
            overview("snap", {}, {})


if __name__ == "__main__":
    unittest.main()
