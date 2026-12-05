"""CSV export of a saved report, one row per KPI."""

import csv
import io

from reporting.delta import shape_delta
from reporting.metrics import metric


def export_delta_text(code, cur, prev):
    """Text of the delta column, e.g. "+20.00%" or "+0.40 pts"."""
    d = shape_delta(code, cur, prev)
    if metric(code)["kind"] == "ratio":
        return f"{d['deltaPoints']:+.2f} pts"
    return f"{d['deltaPercent']:+.2f}%"


def export_csv(report):
    out = io.StringIO()
    w = csv.writer(out, lineterminator="\n")
    w.writerow(["metric", "value", "previous", "delta"])
    for k in report["kpis"]:
        w.writerow([metric(k["metric"])["label"], k["current"], k["previous"],
                    export_delta_text(k["metric"], k["current"], k["previous"])])
    return out.getvalue()
