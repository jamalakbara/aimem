"""KPI cards of a saved report.

A saved report stores, per KPI, the metric code, the current and previous
value, and the delta block computed when the report was saved:

    {"metric": "clicks", "current": 120, "previous": 100,
     "delta": {"deltaType": "percent", "deltaPercent": 20.0}}

Saved reports keep the delta computed at save time. Reports saved before
the delta block existed have no "delta"; it is computed here.
"""

from reporting.delta import shape_delta
from reporting.metrics import metric


def render_kpi(kpi):
    m = metric(kpi["metric"])
    delta = kpi.get("delta") or shape_delta(kpi["metric"], kpi["current"], kpi["previous"])
    return {"metric": kpi["metric"], "label": m["label"], "unit": m["unit"],
            "value": kpi["current"], "delta": dict(delta)}


def render_report(report):
    return {"title": report["title"], "cards": [render_kpi(k) for k in report["kpis"]]}
