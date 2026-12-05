import unittest

from reports.data import block_data

ROWS = [{"campaign": "A", "spend": 10}, {"campaign": "B", "spend": 30}]


class BlockDataTest(unittest.TestCase):
    def test_totals_without_filters(self):
        out = block_data({"id": "b1", "metrics": ["spend"]}, ROWS)
        self.assertEqual(out["totals"], {"spend": 40})

    def test_rows_are_returned(self):
        out = block_data({"id": "b1", "metrics": ["spend"]}, ROWS)
        self.assertEqual([r["campaign"] for r in out["rows"]], ["A", "B"])


if __name__ == "__main__":
    unittest.main()
