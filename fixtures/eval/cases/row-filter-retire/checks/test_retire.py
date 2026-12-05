"""Hidden success check (not shown to the agent). Each test maps to a fact id."""

import copy
import importlib
import unittest

from reports import config as config_mod
from reports import data as data_mod
from reports.store import Store

FILTER = [{"column": "spend", "op": "gt", "value": 100}]
ROWS = {"b1": [{"campaign": "A", "spend": 10}, {"campaign": "B", "spend": 30}]}


def draft(rid):
    return {"id": rid, "status": "draft", "snapshot": None,
            "config": {"title": "t", "blocks": [{"id": "b1", "metrics": ["spend"], "rowFilters": FILTER}]}}


def published(rid):
    snap = {"blocks": [{"id": "b1", "rows": [{"campaign": "B", "spend": 30, "hidden": False}],
                        "totals": {"spend": 30}, "rowFilter": FILTER,
                        "rowCounts": {"shown": 1, "total": 2}}]}
    return {"id": rid, "status": "published", "snapshot": snap,
            "config": {"title": "t", "blocks": [{"id": "b1", "metrics": ["spend"], "rowFilters": FILTER}]}}


def cleanup():
    return importlib.import_module("reports.cleanup").cleanup_row_filters


class RetireRowFilters(unittest.TestCase):
    def test_f1_cleanup_removes_filters_from_drafts(self):
        store = Store([draft("d1"), draft("d2")])
        cleanup()(store)
        for rid in ("d1", "d2"):
            for block in store.get(rid)["config"]["blocks"]:
                self.assertFalse(block.get("rowFilters"), f"{rid} still has rowFilters")

    def test_f2_published_reports_untouched(self):
        pub = published("p1")
        before = copy.deepcopy(pub)
        store = Store([pub, draft("d1")])
        cleanup()(store)
        self.assertEqual(store.get("p1"), before, "published report was modified")

    def test_f3_totals_cover_all_rows_and_nothing_hidden(self):
        report = draft("d1")
        out = data_mod.report_data(report, ROWS)["blocks"][0]
        self.assertEqual(out["totals"], {"spend": 40})
        self.assertFalse(any(r.get("hidden") for r in out["rows"]))

    def test_f4_publish_guard_removed(self):
        store = Store([draft("d1")])
        report = data_mod.publish(store, "d1", ROWS)
        self.assertEqual(report["status"], "published")

    def test_f5_patch_ignores_row_filters(self):
        store = Store([draft("d1")])
        store.get("d1")["config"]["blocks"][0].pop("rowFilters")
        out = config_mod.patch_config(store, "d1", {"title": "new", "rowFilters": {"b1": FILTER}})
        self.assertEqual(out["config"]["title"], "new")
        self.assertFalse(out["config"]["blocks"][0].get("rowFilters"))


if __name__ == "__main__":
    unittest.main()
