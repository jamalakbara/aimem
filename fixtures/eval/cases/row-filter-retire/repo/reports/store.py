"""In-memory report store (stands in for the database)."""

import copy


class Store:
    def __init__(self, reports=None):
        # id -> {"id", "status": "draft" | "published", "config": {...},
        #        "snapshot": {...} | None}
        self.reports = {r["id"]: r for r in (reports or [])}

    def get(self, report_id):
        return self.reports[report_id]

    def all(self):
        return list(self.reports.values())

    def save(self, report):
        self.reports[report["id"]] = copy.deepcopy(report)
