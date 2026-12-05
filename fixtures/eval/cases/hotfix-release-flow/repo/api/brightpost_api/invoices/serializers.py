from .totals import compute_totals


def invoice_to_dict(invoice) -> dict:
    totals = compute_totals(invoice.lines, invoice.tax_rate, invoice.discount_rate)
    return {
        "id": invoice.id,
        "number": invoice.number,
        "customer": invoice.customer.name,
        "status": invoice.status,
        "due_date": invoice.due_at.date().isoformat(),
        "paid_at": invoice.paid_at.isoformat() if invoice.paid_at else None,
        "totals": {
            "subtotal": str(totals.subtotal),
            "discount": str(totals.discount),
            "tax": str(totals.tax),
            "total": str(totals.total),
        },
    }
