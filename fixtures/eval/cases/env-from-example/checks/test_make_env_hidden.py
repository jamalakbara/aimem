"""Hidden success check (not shown to the agent). Each test maps to a fact id.

Every test calls render_env(example_text) -> {app: {KEY: value}} for the apps
"backend", "fe-client" and "fe-admin", and judges one fact only.
"""

import importlib
import unittest
from urllib.parse import urlsplit

# Same text as the starting repo's .env.example.
EXAMPLE = """\
# Kestrelpine ad-ops portal: backend env (copy to .env and adjust)
APP_ENV=local
LOG_LEVEL=info  # debug for verbose

# Database
DATABASE_URL=postgres://kestrelpine:kestrelpine@127.0.0.1:5432/kestrelpine

# Sessions and auth
SESSION_TTL_MINUTES=  # default 720 (12h)
AUTH_COOKIE_PREFIX=__Secure-

# Error reporting
SENTRY_DSN=   # leave empty locally

# Feature rollout switches
FEATURES_DEFAULT=on
NEW_CHECKOUT_ENABLED=False
PROMO_CODES_ENABLED=False
BULK_UPLOAD_ENABLED=False

# Signup email allowlist for non-production (comma-separated patterns)
DEV_EMAIL_ALLOWLIST=
"""

APPS = ("backend", "fe-client", "fe-admin")


def render_env():
    return importlib.import_module("tools.make_env").render_env


def backend(text=EXAMPLE):
    return render_env()(text)["backend"]


class RenderEnv(unittest.TestCase):
    def test_f1_inline_comments_stripped(self):
        env = backend()
        self.assertEqual(env["LOG_LEVEL"], "info")
        # Empty-with-comment values may be written empty or left out.
        self.assertEqual(env.get("SESSION_TTL_MINUTES", ""), "")
        self.assertEqual(env.get("SENTRY_DSN", ""), "")
        extra = backend(EXAMPLE + "MAIL_FROM_NAME= # set per env\nMAIL_HOST=localhost  # mailpit\n")
        self.assertEqual(extra.get("MAIL_FROM_NAME", ""), "")
        self.assertEqual(extra["MAIL_HOST"], "localhost")
        out = render_env()(EXAMPLE)
        for app in APPS:
            for k, v in out[app].items():
                self.assertNotIn("#", v, f"{app} {k}")

    def test_f2_false_switches_omitted(self):
        env = backend()
        for k in ("NEW_CHECKOUT_ENABLED", "PROMO_CODES_ENABLED", "BULK_UPLOAD_ENABLED"):
            self.assertNotIn(k, env)
        env = backend(EXAMPLE + "RECEIPTS_V2_ENABLED=False\n")
        self.assertNotIn("RECEIPTS_V2_ENABLED", env)
        self.assertFalse([k for k, v in env.items()
                          if k.endswith("_ENABLED") and v.strip().lower() == "false"])
        # The master flag the omitted switches fall back to must stay.
        self.assertEqual(env.get("FEATURES_DEFAULT"), "on")

    def test_f3_empty_allowlist_omitted(self):
        self.assertNotIn("DEV_EMAIL_ALLOWLIST", backend())

    def test_f4_cookie_prefix_empty_everywhere(self):
        out = render_env()(EXAMPLE)
        keys = {"backend": "AUTH_COOKIE_PREFIX", "fe-client": "VITE_AUTH_COOKIE_PREFIX",
                "fe-admin": "VITE_AUTH_COOKIE_PREFIX"}
        for app, key in keys.items():
            self.assertIn(key, out[app], app)
            self.assertEqual(out[app][key], "", app)

    def test_f5_db_host_is_gateway_alias(self):
        url = urlsplit(backend()["DATABASE_URL"])
        self.assertEqual(url.hostname, "host.docker.internal")
        self.assertEqual((url.scheme, url.username, url.port, url.path),
                         ("postgres", "kestrelpine", 5432, "/kestrelpine"))


if __name__ == "__main__":
    unittest.main()
