"""Database helpers.

    python -m kestrelpine.db create-all   create every table from the models
"""

import sys

from sqlalchemy import create_engine

from kestrelpine import settings
from kestrelpine.models import Base


def engine():
    return create_engine(settings.load()["database_url"].replace("postgresql://", "postgresql+psycopg://", 1))


def create_all():
    Base.metadata.create_all(engine())


if __name__ == "__main__":
    if sys.argv[1:] == ["create-all"]:
        create_all()
        print("tables created")
    else:
        sys.exit("usage: python -m kestrelpine.db create-all")
