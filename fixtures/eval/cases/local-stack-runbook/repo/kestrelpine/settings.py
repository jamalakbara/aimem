"""Settings from the process environment."""

import base64
import os


class SettingsError(ValueError):
    pass


KEYS = ("ACCESS_TOKEN_KEY", "REFRESH_TOKEN_KEY", "WEBHOOK_SIGNING_KEY")


def _key(env, name):
    """A signing key from NAME_B64 (base64 of the PEM) or NAME_FILE (path)."""
    b64 = env.get(f"{name}_B64")
    if b64:
        try:
            return base64.b64decode(b64, validate=True)
        except ValueError:
            raise SettingsError(f"{name}_B64: not valid base64") from None
    path = env.get(f"{name}_FILE")
    if path:
        try:
            with open(path, "rb") as f:
                return f.read()
        except OSError as e:
            raise SettingsError(f"{name}_FILE: {e}") from None
    raise SettingsError(f"{name}: set {name}_B64 or {name}_FILE")


def load(env=None):
    env = os.environ if env is None else env
    for required in ("DATABASE_URL", "REDIS_URL"):
        if not env.get(required):
            raise SettingsError(f"{required} is required")
    return {
        "app_env": env.get("APP_ENV", "production"),
        "base_url": env.get("APP_BASE_URL", "http://localhost:8000"),
        "database_url": env["DATABASE_URL"],
        "redis_url": env["REDIS_URL"],
        "mail_from": env.get("MAIL_FROM", ""),
        "smtp_url": env.get("SMTP_URL", ""),
        "keys": {name: _key(env, name) for name in KEYS},
    }
