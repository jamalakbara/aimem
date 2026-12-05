from alembic import context
from sqlalchemy import engine_from_config, pool

from kestrelpine import settings
from kestrelpine.models import Base

config = context.config
url = settings.load()["database_url"].replace("postgresql://", "postgresql+psycopg://", 1)
connectable = engine_from_config({"sqlalchemy.url": url}, prefix="sqlalchemy.", poolclass=pool.NullPool)
with connectable.connect() as connection:
    context.configure(connection=connection, target_metadata=Base.metadata)
    with context.begin_transaction():
        context.run_migrations()
