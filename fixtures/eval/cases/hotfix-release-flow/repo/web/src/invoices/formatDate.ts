const fmt = new Intl.DateTimeFormat("en-US", { year: "numeric", month: "short", day: "numeric" });

/** Calendar date of a due date, whether sent as "2026-11-30" or as a full timestamp. */
export function formatDueDate(value: string): string {
  const [y, m, d] = value.slice(0, 10).split("-").map(Number);
  return fmt.format(new Date(y, m - 1, d));
}

export function formatPaidAt(value?: string | null): string {
  return value ? fmt.format(new Date(value)) : "—";
}
