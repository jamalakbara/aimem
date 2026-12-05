"""Loads the env file and settings the way the server does at start.

    python3 -m kestrelpine.boot .env
"""

import sys

from kestrelpine import envfile, settings


def main(argv):
    path = argv[1] if len(argv) > 1 else ".env"
    s = settings.load(envfile.read(path))
    on = ",".join(f for f, v in s["features"].items() if v) or "-"
    print(f"boot ok: app_env={s['app_env']} db={s['database_url']} "
          f"cookie_prefix={s['cookie_prefix']!r} features={on} "
          f"dev_email_allowlist={s['dev_email_allowlist']}")


if __name__ == "__main__":
    main(sys.argv)
