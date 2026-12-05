import unittest

from reporting.export import export_csv, export_delta_text


class ExportTest(unittest.TestCase):
    def test_count_text(self):
        self.assertEqual(export_delta_text("clicks", 120, 100), "+20.00%")

    def test_ratio_text_in_points(self):
        self.assertEqual(export_delta_text("click_rate", 2.4, 2.0), "+0.40 pts")

    def test_csv(self):
        report = {"title": "Weekly", "kpis": [
            {"metric": "clicks", "current": 120, "previous": 100},
            {"metric": "click_rate", "current": 2.4, "previous": 2.0}]}
        self.assertEqual(export_csv(report).splitlines(), [
            "metric,value,previous,delta",
            "Clicks,120,100,+20.00%",
            "Click rate,2.4,2.0,+0.40 pts"])

    def test_csv_uses_saved_delta(self):
        report = {"title": "Weekly", "kpis": [
            {"metric": "clicks", "current": 120, "previous": 100,
             "delta": {"deltaType": "percent", "deltaPercent": 12.5}}]}
        self.assertEqual(export_csv(report).splitlines()[1], "Clicks,120,100,+12.50%")


if __name__ == "__main__":
    unittest.main()
