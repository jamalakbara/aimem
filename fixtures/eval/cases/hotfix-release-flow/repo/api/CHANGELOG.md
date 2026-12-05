# Changelog

## [2.14.1] - 2026-11-19

### Fixed
- Invoice `due_date` is serialized as a plain date (`YYYY-MM-DD`) so clients
  no longer show it one day early in negative UTC offsets.

## [2.14.0] - 2026-11-12

### Added
- `paid_at` on the invoice response (null until the invoice is paid).

## [2.13.2] - 2026-10-28

### Fixed
- Reminder emails no longer go out for voided invoices.
