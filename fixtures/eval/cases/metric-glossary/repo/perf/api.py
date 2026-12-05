"""Handlers for GET performance/{platform}/* (client and admin)."""


class NotFound(Exception):
    status = 404


PLATFORMS = {"meta": "meta", "tiktok": "tiktok", "google-ads": "google_ads", "shopee": "shopee"}


def platform_id(slug):
    try:
        return PLATFORMS[slug]
    except KeyError:
        raise NotFound(f"unknown platform {slug}") from None


def overview(slug, current, previous):
    platform_id(slug)
    return {"current": current, "previous": previous,
            "percentage": {k: _pct(current[k], previous.get(k)) for k in current}}


def _pct(cur, prev):
    if not prev:
        return None
    return round((cur - prev) / prev * 100, 2)
