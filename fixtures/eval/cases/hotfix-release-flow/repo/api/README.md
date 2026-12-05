# kestrelpine-api

Backend for Kestrelpine: invoices, customers, PDF rendering and reminders.

## Development

```
python -m venv .venv && . .venv/bin/activate
pip install -e '.[dev]'
docker compose up -d db
pytest
```

Without Docker, set `KESTRELPINE_TEST_DB=sqlite` to run the tests against an
in-memory SQLite database.

Lint: `ruff check .`
