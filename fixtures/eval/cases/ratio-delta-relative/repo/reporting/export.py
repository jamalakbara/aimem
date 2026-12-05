"""CSV export of a saved report, one row per KPI.

Like the cards (report.py), a saved KPI exports the delta stored at save
time; KPIs saved without one get it computed here.
"""

import csv
import io

from reporting.delta import shape_delta
from reporting.metrics import metric


def export_delta_text(code, cur, prev):
    """Text of the delta column, e.g. "+20.00%" or "+0.40 pts"."""
    return _delta_text(code, shape_delta(code, cur, prev))


def _delta_text(code, d):
    if metric(code)["kind"] == "ratio":
        return f"{d['deltaPoints']:+.2f} pts"
    return f"{d['deltaPercent']:+.2f}%"


def export_csv(report):
    out = io.StringIO()
    w = csv.writer(out, lineterminator="\n")
    w.writerow(["metric", "value", "previous", "delta"])
    for k in report["kpis"]:
        d = k.get("delta") or shape_delta(k["metric"], k["current"], k["previous"])
        w.writerow([metric(k["metric"])["label"], k["current"], k["previous"],
                    _delta_text(k["metric"], d)])
    return out.getvalue()
