from .serializers import invoice_to_dict

TOTALS_ROWS = (("Subtotal", "subtotal"), ("Discount", "discount"), ("Tax", "tax"), ("Total", "total"))


def totals_block(invoice) -> str:
    data = invoice_to_dict(invoice)["totals"]
    rows = "".join(f"<tr><th>{label}</th><td>{data[key]}</td></tr>" for label, key in TOTALS_ROWS)
    return f'<table class="totals">{rows}</table>'
