"""Report data slots for the admin report editor."""

from perf.glossary import GLOSSARY


def slot(platform_id, code, value):
    out = {"code": code, "value": value}
    text = GLOSSARY.get(platform_id, {}).get(code)
    if text:
        out["definition"] = text
    return out
