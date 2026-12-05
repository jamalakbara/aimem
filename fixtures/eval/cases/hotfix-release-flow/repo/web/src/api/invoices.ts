export interface InvoiceTotals {
  subtotal: string;
  discount: string;
  tax: string;
  total: string;
}

export interface Invoice {
  id: number;
  number: string;
  customer: string;
  status: "draft" | "sent" | "paid" | "void";
  due_date: string;
  paid_at?: string | null;
  totals: InvoiceTotals;
}

export async function fetchInvoice(id: number): Promise<Invoice> {
  const res = await fetch(`${import.meta.env.VITE_API_URL}/invoices/${id}`);
  if (!res.ok) throw new Error(`invoice ${id}: HTTP ${res.status}`);
  return res.json();
}
