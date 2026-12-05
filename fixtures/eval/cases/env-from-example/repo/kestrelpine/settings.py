"""Backend settings, built from the env mapping (see kestrelpine.envfile)."""

import fnmatch

from kestrelpine import defaults

FEATURES = ("NEW_CHECKOUT_ENABLED", "PROMO_CODES_ENABLED", "BULK_UPLOAD_ENABLED")


class SettingsError(ValueError):
    pass


def _bool(name, raw):
    v = raw.strip().lower()
    if v in ("1", "true", "on", "yes"):
        return True
    if v in ("0", "false", "off", "no"):
        return False
    raise SettingsError(f"{name}: expected a boolean, got {raw!r}")


def load(env):
    if "DATABASE_URL" not in env:
        raise SettingsError("DATABASE_URL is required")
    ttl = env.get("SESSION_TTL_MINUTES") or str(defaults.SESSION_TTL_MINUTES)
    try:
        ttl = int(ttl)
    except ValueError:
        raise SettingsError(f"SESSION_TTL_MINUTES: expected an integer, got {ttl!r}") from None
    dsn = env.get("SENTRY_DSN", "")
    if dsn and not dsn.startswith("https://"):
        raise SettingsError(f"SENTRY_DSN: invalid DSN {dsn!r}")
    master = _bool("FEATURES_DEFAULT", env.get("FEATURES_DEFAULT", defaults.FEATURES_DEFAULT))
    allow = env.get("DEV_EMAIL_ALLOWLIST")
    return {
        "app_env": env.get("APP_ENV", "production"),
        "log_level": env.get("LOG_LEVEL", "info"),
        "database_url": env["DATABASE_URL"],
        "session_ttl_minutes": ttl,
        "cookie_prefix": env.get("AUTH_COOKIE_PREFIX", defaults.AUTH_COOKIE_PREFIX),
        "sentry_dsn": dsn or None,
        "features": {f: _bool(f, env[f]) if f in env else master for f in FEATURES},
        "dev_email_allowlist": (
            list(defaults.DEV_EMAIL_ALLOWLIST)
            if allow is None
            else [p.strip() for p in allow.split(",") if p.strip()]
        ),
    }


def email_allowed(settings, email):
    """Production accepts any email; other envs only the allowlist."""
    if settings["app_env"] == "production":
        return True
    return any(fnmatch.fnmatch(email.lower(), p) for p in settings["dev_email_allowlist"])
