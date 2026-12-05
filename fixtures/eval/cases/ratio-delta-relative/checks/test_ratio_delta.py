"""Hidden success check (not shown to the agent). Each test maps to a fact id."""

import importlib
import unittest


def fn(module, name):
    return getattr(importlib.import_module(module), name)


class RatioDelta(unittest.TestCase):
    def test_f1_x_unit_ratios_relative_percent(self):
        shape = fn("reporting.delta", "shape_delta")
        d = shape("return_ratio", 21.77, 19.63)
        self.assertEqual(d["deltaType"], "percent")
        self.assertAlmostEqual(d["deltaPercent"], 10.9, delta=0.01)
        d = shape("frequency", 2.5, 2.0)
        self.assertEqual(d["deltaType"], "percent")
        self.assertAlmostEqual(d["deltaPercent"], 25.0, delta=0.01)

    def test_f1b_percent_unit_ratio_relative_percent(self):
        shape = fn("reporting.delta", "shape_delta")
        d = shape("click_rate", 2.4, 2.0)
        self.assertEqual(d["deltaType"], "percent")
        self.assertAlmostEqual(d["deltaPercent"], 20.0, delta=0.01)

    def test_f2_previous_zero_gives_null(self):
        # %-unit ratio and a count, so this does not depend on F1's x-unit scope.
        shape = fn("reporting.delta", "shape_delta")
        for code, cur in (("click_rate", 1.2), ("conversions", 30)):
            d = shape(code, cur, 0)
            self.assertIn("deltaPercent", d, code)
            self.assertIsNone(d["deltaPercent"], code)

    def test_f3_saved_point_delta_recomputed(self):
        render = fn("reporting.report", "render_kpi")
        kpi = {"metric": "conversion_rate", "current": 1.5, "previous": 2.0,
               "delta": {"deltaType": "point", "deltaPoints": -0.5}}
        d = render(kpi)["delta"]
        self.assertEqual(d["deltaType"], "percent")
        self.assertAlmostEqual(d["deltaPercent"], -25.0, delta=0.01)

    def test_f4_export_text_is_percent(self):
        text = fn("reporting.export", "export_delta_text")
        self.assertEqual(text("click_rate", 2.4, 2.0), "+20.00%")
        self.assertEqual(text("conversion_rate", 1.5, 2.0), "-25.00%")


if __name__ == "__main__":
    unittest.main()
