"""Delta formatter from the first admin export. Not imported anywhere since
the reporting package took over; kept until the old admin export is deleted.
"""


def pct_change(cur, prev):
    if prev == 0:
        return float("inf")
    return round((cur - prev) / prev * 100, 2)
