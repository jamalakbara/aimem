"""index on orders.status

Revision ID: 0003_order_status_index
"""

from alembic import op

revision = "0003_order_status_index"
down_revision = "0002_campaign_budget"


def upgrade():
    op.create_index("ix_orders_status", "orders", ["status"])


def downgrade():
    op.drop_index("ix_orders_status", "orders")
