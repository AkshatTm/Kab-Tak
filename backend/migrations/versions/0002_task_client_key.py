"""idempotency key for task creation

Revision ID: 0002
Revises: 0001
"""

import sqlalchemy as sa
from alembic import op

revision = "0002"
down_revision = "0001"


def upgrade() -> None:
    # plain ADD COLUMN: the table is not rebuilt, existing rows stay as they are
    op.add_column("tasks", sa.Column("client_key", sa.String))
    op.create_index("ix_tasks_client_key", "tasks", ["client_key"], unique=True)
