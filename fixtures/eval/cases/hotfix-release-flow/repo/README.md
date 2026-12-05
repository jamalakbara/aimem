# Kestrelpine workspace

Kestrelpine is a small invoicing app (synthetic example project). This
workspace checks out its two repositories side by side:

| Folder | Repository | Stack |
|--------|------------|-------|
| `api/` | Kestrelpine backend | Python 3.12, FastAPI, PostgreSQL |
| `web/` | Kestrelpine frontend | TypeScript, React, Vite |

Each folder is its own git repository with its own pull requests and its
own deploy. Run commands from inside the folder.

Invoice PDFs are rendered by the backend (`api/kestrelpine_api/invoices/pdf.py`).
The web app shows the same totals in the invoice preview
(`web/src/invoices/InvoiceTotals.tsx`).

This snapshot keeps only the invoice code of each repository; customers,
reminders, exports, CI config and the rest are left out.
