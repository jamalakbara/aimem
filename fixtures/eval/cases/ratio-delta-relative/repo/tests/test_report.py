import unittest

from reporting.report import render_kpi, render_report


class RenderKpiTest(unittest.TestCase):
    def test_saved_delta_is_kept(self):
        kpi = {"metric": "click_rate", "current": 2.4, "previous": 2.0,
               "delta": {"deltaType": "point", "deltaPoints": 0.4}}
        self.assertEqual(render_kpi(kpi)["delta"], {"deltaType": "point", "deltaPoints": 0.4})

    def test_missing_delta_is_computed(self):
        kpi = {"metric": "clicks", "current": 120, "previous": 100}
        card = render_kpi(kpi)
        self.assertEqual(card["label"], "Clicks")
        self.assertEqual(card["delta"], {"deltaType": "percent", "deltaPercent": 20.0})

    def test_report_cards(self):
        report = {"title": "Weekly", "kpis": [{"metric": "spend", "current": 90, "previous": 120}]}
        self.assertEqual([c["metric"] for c in render_report(report)["cards"]], ["spend"])


if __name__ == "__main__":
    unittest.main()
