"""Makes the local backend .env from .env.example.

    python3 -m tools.make_env      # writes .env next to .env.example
"""

import pathlib

from kestrelpine.envfile import parse


def parse_example(text):
    """[(key, value)] from the example file, in order."""
    return parse(text)


def render_backend_env(example_text):
    """The backend env: a copy of the example."""
    return dict(parse_example(example_text))


def format_env(env):
    return "".join(f"{k}={v}\n" for k, v in env.items())


def main():
    root = pathlib.Path(__file__).resolve().parent.parent
    example = (root / ".env.example").read_text(encoding="utf-8")
    (root / ".env").write_text(format_env(render_backend_env(example)), encoding="utf-8")
    print(f"wrote {root / '.env'}")


if __name__ == "__main__":
    main()
