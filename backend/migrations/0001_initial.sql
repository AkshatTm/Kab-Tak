CREATE TABLE categories (
	id VARCHAR NOT NULL, 
	name VARCHAR NOT NULL, 
	parent_id VARCHAR, 
	created_at DATETIME NOT NULL, 
	PRIMARY KEY (id), 
	UNIQUE (name), 
	FOREIGN KEY(parent_id) REFERENCES categories (id)
);
CREATE TABLE part_types (
	id VARCHAR NOT NULL, 
	"key" VARCHAR NOT NULL, 
	unit VARCHAR NOT NULL, 
	label VARCHAR NOT NULL, 
	PRIMARY KEY (id), 
	UNIQUE ("key")
);
CREATE TABLE tasks (
	id VARCHAR NOT NULL, 
	title VARCHAR NOT NULL, 
	raw_text VARCHAR, 
	category_id VARCHAR, 
	estimate_min INTEGER, 
	status VARCHAR NOT NULL, 
	outcome VARCHAR, 
	tentative BOOLEAN NOT NULL, 
	familiarity VARCHAR, 
	source VARCHAR NOT NULL, 
	created_at DATETIME NOT NULL, 
	started_at DATETIME, 
	stopped_at DATETIME, 
	active_min FLOAT, 
	wall_min FLOAT, 
	PRIMARY KEY (id), 
	FOREIGN KEY(category_id) REFERENCES categories (id)
);
CREATE TABLE task_parts (
	id VARCHAR NOT NULL, 
	task_id VARCHAR NOT NULL, 
	part_type_id VARCHAR NOT NULL, 
	planned_qty FLOAT NOT NULL, 
	completed_qty FLOAT, 
	"order" INTEGER NOT NULL, 
	PRIMARY KEY (id), 
	FOREIGN KEY(task_id) REFERENCES tasks (id), 
	FOREIGN KEY(part_type_id) REFERENCES part_types (id)
);
CREATE TABLE sessions (
	id VARCHAR NOT NULL, 
	task_id VARCHAR NOT NULL, 
	start_at DATETIME NOT NULL, 
	end_at DATETIME, 
	end_reason VARCHAR, 
	PRIMARY KEY (id), 
	FOREIGN KEY(task_id) REFERENCES tasks (id)
);
CREATE TABLE predictions (
	id VARCHAR NOT NULL, 
	task_id VARCHAR NOT NULL, 
	model_level VARCHAR NOT NULL, 
	model_version VARCHAR NOT NULL, 
	point_min FLOAT NOT NULL, 
	low_min FLOAT NOT NULL, 
	high_min FLOAT NOT NULL, 
	shown BOOLEAN NOT NULL, 
	created_at DATETIME NOT NULL, 
	PRIMARY KEY (id), 
	FOREIGN KEY(task_id) REFERENCES tasks (id)
);
CREATE TABLE corrections (
	id VARCHAR NOT NULL, 
	raw_text VARCHAR NOT NULL, 
	llm_output_json JSON NOT NULL, 
	corrected_json JSON NOT NULL, 
	created_at DATETIME NOT NULL, 
	PRIMARY KEY (id)
);
CREATE TABLE llm_calls (
	id VARCHAR NOT NULL, 
	provider VARCHAR NOT NULL, 
	model VARCHAR NOT NULL, 
	latency_ms INTEGER NOT NULL, 
	ok BOOLEAN NOT NULL, 
	error VARCHAR, 
	prompt_tokens INTEGER, 
	completion_tokens INTEGER, 
	created_at DATETIME NOT NULL, 
	PRIMARY KEY (id)
);
CREATE TABLE settings (
	"key" VARCHAR NOT NULL, 
	value_json JSON NOT NULL, 
	PRIMARY KEY ("key")
);
CREATE TABLE events (
	id VARCHAR NOT NULL, 
	task_id VARCHAR, 
	type VARCHAR NOT NULL, 
	payload_json JSON, 
	created_at DATETIME NOT NULL, 
	PRIMARY KEY (id), 
	FOREIGN KEY(task_id) REFERENCES tasks (id)
);
