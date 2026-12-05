"""Reads the backend env file (KEY=VALUE, one per line)."""


def parse(text):
    """Returns [(key, value)] in file order.

    Blank lines and lines starting with '#' are skipped. Everything after
    the first '=' is the value, with surrounding whitespace removed.
    """
    out = []
    for raw in text.splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        key, sep, value = line.partition("=")
        if not sep:
            raise ValueError(f"not KEY=VALUE: {raw!r}")
        out.append((key.strip(), value.strip()))
    return out


def read(path):
    with open(path, encoding="utf-8") as f:
        return dict(parse(f.read()))
