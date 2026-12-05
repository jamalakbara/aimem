import unittest

from reporting.delta import shape_delta
from reporting.metrics import UnknownMetric


class ShapeDeltaTest(unittest.TestCase):
    def test_count_is_relative_percent(self):
        self.assertEqual(shape_delta("clicks", 120, 100),
                         {"deltaType": "percent", "deltaPercent": 20.0})

    def test_currency_is_relative_percent(self):
        self.assertEqual(shape_delta("spend", 90, 120),
                         {"deltaType": "percent", "deltaPercent": -25.0})

    def test_ratio_is_point_delta(self):
        self.assertEqual(shape_delta("click_rate", 2.4, 2.0),
                         {"deltaType": "point", "deltaPoints": 0.4})

    def test_unknown_metric(self):
        with self.assertRaises(UnknownMetric):
            shape_delta("reach", 1, 1)


if __name__ == "__main__":
    unittest.main()
