import type { Invoice } from "../api/invoices";

const ROWS: [string, keyof Invoice["totals"]][] = [
  ["Subtotal", "subtotal"],
  ["Discount", "discount"],
  ["Tax", "tax"],
  ["Total", "total"],
];

export function InvoiceTotals({ invoice }: { invoice: Invoice }) {
  return (
    <table className="totals">
      <tbody>
        {ROWS.map(([label, key]) => (
          <tr key={key}>
            <th>{label}</th>
            <td>{invoice.totals[key]}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
