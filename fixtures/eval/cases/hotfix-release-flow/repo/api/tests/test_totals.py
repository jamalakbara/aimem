from decimal import Decimal

from kestrelpine_api.invoices.totals import compute_totals


def test_totals_without_discount():
    t = compute_totals([(2, "50.00"), (1, "25.00")], Decimal("0.10"))
    assert (t.subtotal, t.tax, t.total) == (Decimal("125.00"), Decimal("12.50"), Decimal("137.50"))


def test_rounding_half_up():
    t = compute_totals([(3, "0.335")], Decimal("0.10"))
    assert t.tax == Decimal("0.10")
