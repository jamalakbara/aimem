"""Delta between the current and the previous period for a KPI card.

Counts and currency use a relative change in percent. Ratio metrics are
already rates, so they use a point delta (current - previous) instead.
"""

from reporting.metrics import metric

# Metric kinds that get a point delta instead of a relative percent.
POINT_DELTA_KINDS = {"ratio"}


def shape_delta(code, cur, prev):
    """Delta block of a KPI card, one of:
    {"deltaType": "percent", "deltaPercent": float}
    {"deltaType": "point", "deltaPoints": float}
    """
    m = metric(code)
    if m["kind"] in POINT_DELTA_KINDS:
        return {"deltaType": "point", "deltaPoints": round(cur - prev, 2)}
    return {"deltaType": "percent", "deltaPercent": _relative(cur, prev)}


def _relative(cur, prev):
    if prev == 0:
        return 0.0  # avoid ZeroDivisionError
    return round((cur - prev) / prev * 100, 2)
