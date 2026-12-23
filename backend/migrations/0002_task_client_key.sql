ALTER TABLE tasks ADD COLUMN client_key VARCHAR;
CREATE UNIQUE INDEX ix_tasks_client_key ON tasks (client_key);
