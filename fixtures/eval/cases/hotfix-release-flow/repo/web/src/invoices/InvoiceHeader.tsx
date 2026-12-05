import type { Invoice } from "../api/invoices";
import { formatDueDate, formatPaidAt } from "./formatDate";

export function InvoiceHeader({ invoice }: { invoice: Invoice }) {
  return (
    <header className="invoice-header">
      <h1>{invoice.number}</h1>
      <p>{invoice.customer}</p>
      <dl>
        <dt>Due</dt>
        <dd>{formatDueDate(invoice.due_date)}</dd>
        <dt>Paid on</dt>
        <dd>{formatPaidAt(invoice.paid_at)}</dd>
      </dl>
    </header>
  );
}
