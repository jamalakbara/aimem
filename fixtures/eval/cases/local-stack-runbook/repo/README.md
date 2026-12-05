# kestrelpine-api

API and background worker of the Kestrelpine ad-ops portal (synthetic example
project). Advertisers book ad packages; the worker sends order and invoice
emails and syncs campaign stats.

## Stack

- `app`: the HTTP API (`python -m kestrelpine.app`, port 8000)
- `worker`: background jobs and outgoing email (`python -m kestrelpine.worker`)
- `cache`: Redis, used for the job queue and rate limits
- `db`: Postgres 15 (same major version as CI)

## Local dev

1. `cp .env.example .env` and fill in the values.
2. Put the three signing keys in `./keys/` (`access.pem`, `refresh.pem`,
   `webhook.pem`); ask a teammate for dev keys.
3. Start the stack: `docker compose --profile db up -d`
4. Create the schema:

   ```
   docker compose exec app alembic stamp 0001_baseline
   docker compose exec app alembic upgrade head
   ```

5. Open http://localhost:8000/health

Sample data dumps from the team live in `seed/` (not committed, ask in chat).

Run the tests: `python3 -m unittest discover -s tests -q`
