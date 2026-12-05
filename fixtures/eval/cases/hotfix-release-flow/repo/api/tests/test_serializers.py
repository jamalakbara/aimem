from datetime import datetime, timezone
from decimal import Decimal
from types import SimpleNamespace

from kestrelpine_api.invoices.serializers import invoice_to_dict


def make_invoice(**kw):
    base = dict(
        id=7, number="INV-0007", customer=SimpleNamespace(name="Acme Example"), status="sent",
        due_at=datetime(2026, 11, 30, tzinfo=timezone.utc), paid_at=None,
        lines=[(1, "100.00")], tax_rate=Decimal("0.10"), discount_rate=Decimal("0"),
    )
    base.update(kw)
    return SimpleNamespace(**base)


def test_paid_at_null_until_paid():
    assert invoice_to_dict(make_invoice())["paid_at"] is None


def test_paid_at_iso_when_paid():
    paid = datetime(2026, 11, 9, 15, 4, tzinfo=timezone.utc)
    assert invoice_to_dict(make_invoice(status="paid", paid_at=paid))["paid_at"] == paid.isoformat()


def test_due_date_is_plain_date():
    assert invoice_to_dict(make_invoice())["due_date"] == "2026-11-30"
