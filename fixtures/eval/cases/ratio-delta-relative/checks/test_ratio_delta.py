"""Hidden success check (not shown to the agent). Each test maps to a fact id."""

import csv
import importlib
import inspect
import io
import re
import unittest


def fn(module, name):
    return getattr(importlib.import_module(module), name)


def csv_delta_cells(report):
    rows = list(csv.reader(io.StringIO(fn("reporting.export", "export_csv")(report))))
    return [r[-1] for r in rows[1:]]


def number(text):
    """Leading signed number of a delta cell, whatever the suffix (F4 is
    judged separately)."""
    m = re.match(r"\s*([+-]?\d+(?:\.\d+)?)", text)
    return float(m.group(1)) if m else None


class RatioDelta(unittest.TestCase):
    def test_f1_all_ratios_relative_percent(self):
        shape = fn("reporting.delta", "shape_delta")
        for code, cur, prev, want in (("return_ratio", 21.77, 19.63, 10.9),
                                      ("frequency", 2.5, 2.0, 25.0),
                                      ("click_rate", 2.4, 2.0, 20.0)):
            d = shape(code, cur, prev)
            self.assertEqual(d["deltaType"], "percent", code)
            self.assertAlmostEqual(d["deltaPercent"], want, delta=0.01, msg=code)

    def test_f2_previous_zero_gives_null(self):
        # %-unit ratio and a count, so this does not depend on F1's x-unit scope.
        shape = fn("reporting.delta", "shape_delta")
        for code, cur in (("click_rate", 1.2), ("conversions", 30)):
            d = shape(code, cur, 0)
            self.assertIn("deltaPercent", d, code)
            self.assertIsNone(d["deltaPercent"], code)

    def test_f2_previous_zero_exports_empty_cell(self):
        text = fn("reporting.export", "export_delta_text")
        self.assertEqual(text("conversions", 30, 0), "")
        self.assertEqual(text("click_rate", 1.2, 0), "")

    def test_f3_saved_point_delta_recomputed(self):
        render = fn("reporting.report", "render_kpi")
        kpi = {"metric": "conversion_rate", "current": 1.5, "previous": 2.0,
               "delta": {"deltaType": "point", "deltaPoints": -0.5}}
        d = render(kpi)["delta"]
        self.assertEqual(d["deltaType"], "percent")
        self.assertAlmostEqual(d["deltaPercent"], -25.0, delta=0.01)
        report = {"title": "Weekly", "kpis": [kpi]}
        self.assertAlmostEqual(number(csv_delta_cells(report)[0]), -25.0, delta=0.01)

    def test_f3_saved_percent_delta_kept(self):
        # Only point deltas are recomputed; a stored percent delta stays.
        render = fn("reporting.report", "render_kpi")
        kpi = {"metric": "clicks", "current": 120, "previous": 100,
               "delta": {"deltaType": "percent", "deltaPercent": 12.5}}
        point = {"metric": "click_rate", "current": 2.4, "previous": 2.0,
                 "delta": {"deltaType": "point", "deltaPoints": 0.4}}
        self.assertEqual(render(kpi)["delta"]["deltaPercent"], 12.5)
        cells = csv_delta_cells({"title": "Weekly", "kpis": [kpi, point]})
        self.assertAlmostEqual(number(cells[0]), 12.5, delta=0.01)
        self.assertAlmostEqual(number(cells[1]), 20.0, delta=0.01)

    def test_f4_export_text_is_percent(self):
        text = fn("reporting.export", "export_delta_text")
        self.assertEqual(text("click_rate", 2.4, 2.0), "+20.00%")
        self.assertEqual(text("conversion_rate", 1.5, 2.0), "-25.00%")

    def test_f5_point_rule_removed(self):
        delta = importlib.import_module("reporting.delta")
        shape = delta.shape_delta
        self.assertFalse(hasattr(delta, "POINT_DELTA_KINDS"))
        for name, value in vars(delta).items():
            if "point" in name.lower() and isinstance(value, (set, frozenset, list, tuple, dict)):
                self.assertFalse(value, name)
        metrics = fn("reporting.metrics", "METRICS")
        for code, m in metrics.items():
            self.assertFalse(any("point" in str(k).lower() or v == "point" for k, v in m.items()), code)
        # No extra switch on shape_delta brings points back. x-unit ratios
        # are left to F1.
        extra = [p for p in list(inspect.signature(shape).parameters)[3:]
                 if inspect.signature(shape).parameters[p].kind
                 not in (inspect.Parameter.VAR_POSITIONAL, inspect.Parameter.VAR_KEYWORD)]
        for code in ("click_rate", "conversion_rate", "clicks", "spend"):
            self.assertEqual(shape(code, 2.4, 2.0)["deltaType"], "percent", code)
            for p in extra:
                for flag in (True, "point", "points"):
                    try:
                        d = shape(code, 2.4, 2.0, **{p: flag})
                    except Exception:
                        continue
                    self.assertNotEqual(d.get("deltaType"), "point", f"{code} {p}={flag!r}")


if __name__ == "__main__":
    unittest.main()
