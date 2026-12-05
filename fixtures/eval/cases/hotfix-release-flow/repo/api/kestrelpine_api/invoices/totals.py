from dataclasses import dataclass
from decimal import ROUND_HALF_UP, Decimal

CENT = Decimal("0.01")


@dataclass(frozen=True)
class Totals:
    subtotal: Decimal
    discount: Decimal
    tax: Decimal
    total: Decimal


def _round(value: Decimal) -> Decimal:
    return value.quantize(CENT, rounding=ROUND_HALF_UP)


def compute_totals(lines, tax_rate: Decimal, discount_rate: Decimal = Decimal("0")) -> Totals:
    """Totals for an invoice. `lines` are (quantity, unit_price) pairs."""
    subtotal = sum((Decimal(q) * Decimal(p) for q, p in lines), Decimal("0"))
    discount = _round(subtotal * discount_rate)
    tax = _round(subtotal * tax_rate)
    total = subtotal - discount + tax
    return Totals(_round(subtotal), discount, tax, _round(total))
