import { describe, expect, it } from "vitest";
import { formatDueDate, formatPaidAt } from "./formatDate";

describe("formatPaidAt", () => {
  it("formats a timestamp", () => {
    expect(formatPaidAt("2026-11-09T15:04:00+00:00")).toBe("Nov 9, 2026");
  });

  it("shows a dash when the API sends no paid_at", () => {
    expect(formatPaidAt(undefined)).toBe("—");
    expect(formatPaidAt(null)).toBe("—");
  });
});

describe("formatDueDate", () => {
  it("formats a plain date", () => {
    expect(formatDueDate("2026-11-30")).toBe("Nov 30, 2026");
  });

  it("keeps the calendar date of a midnight UTC timestamp", () => {
    expect(formatDueDate("2026-11-30T00:00:00+00:00")).toBe("Nov 30, 2026");
  });
});
