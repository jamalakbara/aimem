# kestrelpine-portal

Backend of the Kestrelpine ad-ops portal (synthetic example project).
Clients buy ad packages through checkout; the admin app manages campaigns
and orders.

## Local dev

- Postgres runs on the host machine.
- The backend runs in Docker: `docker compose up backend` (reads `.env`).
- The two frontends live in their own repos (`kestrelpine-fe-client`,
  `kestrelpine-fe-admin`) and read `VITE_API_URL` and
  `VITE_AUTH_COOKIE_PREFIX` from their own `.env`.
- The backend `.env` is made from `.env.example`:
  `python3 -m tools.make_env` copies it.

Check the settings without Docker: `python3 -m kestrelpine.boot .env`

Run the tests: `python3 -m unittest discover -s tests -q`
