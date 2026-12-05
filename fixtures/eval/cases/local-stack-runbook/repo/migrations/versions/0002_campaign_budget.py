"""campaign budget column

Revision ID: 0002_campaign_budget
"""

import sqlalchemy as sa
from alembic import op

revision = "0002_campaign_budget"
down_revision = "0001_baseline"


def upgrade():
    op.add_column("campaigns", sa.Column("budget", sa.Numeric(12, 2), server_default="0"))


def downgrade():
    op.drop_column("campaigns", "budget")
