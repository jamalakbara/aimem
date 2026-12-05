"""HTTP API entry point (trimmed for the example project)."""

from brightpost import settings


def main():
    cfg = settings.load()
    print(f"api listening on :8000 (env={cfg['app_env']})")


if __name__ == "__main__":
    main()
