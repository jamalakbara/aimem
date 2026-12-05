"""Metric registry for the Kestrelpine reporting portal.

kind: count | currency | ratio.
unit: how the value is displayed. "%" values are already percentages
(click rate 2.4 means 2.4%), "x" values are multiples (return ratio 3.1x).
"""


class UnknownMetric(KeyError):
    pass


METRICS = {
    "impressions": {"label": "Impressions", "kind": "count", "unit": None},
    "clicks": {"label": "Clicks", "kind": "count", "unit": None},
    "conversions": {"label": "Conversions", "kind": "count", "unit": None},
    "spend": {"label": "Spend", "kind": "currency", "unit": "IDR"},
    "revenue": {"label": "Revenue", "kind": "currency", "unit": "IDR"},
    "click_rate": {"label": "Click rate", "kind": "ratio", "unit": "%"},
    "conversion_rate": {"label": "Conversion rate", "kind": "ratio", "unit": "%"},
    "return_ratio": {"label": "Return ratio", "kind": "ratio", "unit": "x"},
    "frequency": {"label": "Frequency", "kind": "ratio", "unit": "x"},
}


def metric(code):
    try:
        return METRICS[code]
    except KeyError:
        raise UnknownMetric(code) from None
