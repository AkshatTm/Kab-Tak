PRAGMA foreign_keys=OFF;
BEGIN TRANSACTION;
CREATE TABLE alembic_version (
	version_num VARCHAR(32) NOT NULL, 
	CONSTRAINT alembic_version_pkc PRIMARY KEY (version_num)
);
INSERT INTO "alembic_version" VALUES('0002');
CREATE TABLE categories (
	id VARCHAR NOT NULL, 
	name VARCHAR NOT NULL, 
	parent_id VARCHAR, 
	created_at DATETIME NOT NULL, 
	PRIMARY KEY (id), 
	UNIQUE (name), 
	FOREIGN KEY(parent_id) REFERENCES categories (id)
);
INSERT INTO "categories" VALUES('00000000-0000-4000-8000-000000000010','DSA',NULL,'2026-01-01 12:00:00.000000');
INSERT INTO "categories" VALUES('00000000-0000-4000-8000-000000000011','Theory subject',NULL,'2026-01-01 12:00:00.000000');
INSERT INTO "categories" VALUES('00000000-0000-4000-8000-000000000012','Assignment',NULL,'2026-01-01 12:00:00.000000');
INSERT INTO "categories" VALUES('00000000-0000-4000-8000-000000000013','Project coding',NULL,'2026-01-01 12:00:00.000000');
INSERT INTO "categories" VALUES('00000000-0000-4000-8000-000000000014','Admin',NULL,'2026-01-01 12:00:00.000000');
CREATE TABLE corrections (
	id VARCHAR NOT NULL, 
	raw_text VARCHAR NOT NULL, 
	llm_output_json JSON NOT NULL, 
	corrected_json JSON NOT NULL, 
	created_at DATETIME NOT NULL, 
	PRIMARY KEY (id)
);
INSERT INTO "corrections" VALUES('c-1','+graphs','{}','{"title": "\u0917\u094d\u0930\u093e\u092b\u093c", "estimate_min": null, "parts": [], "n": 2.0}','2026-01-02 09:00:00.000000');
CREATE TABLE events (
	id VARCHAR NOT NULL, 
	task_id VARCHAR, 
	type VARCHAR NOT NULL, 
	payload_json JSON, 
	created_at DATETIME NOT NULL, 
	PRIMARY KEY (id), 
	FOREIGN KEY(task_id) REFERENCES tasks (id)
);
INSERT INTO "events" VALUES('e-1','task-1','task_started','{"at": "2026-01-02T09:00:00+00:00"}','2026-01-02 09:00:00.000000');
INSERT INTO "events" VALUES('e-2',NULL,'note',NULL,'2026-01-02 09:25:30.500000');
INSERT INTO "events" VALUES('e-3','task-1','task_created','{}','2026-01-02 09:25:30.500000');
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
INSERT INTO "llm_calls" VALUES('l-1','groq','m',120,0,'APIError: bad ***',NULL,NULL,'2026-01-02 09:00:00.000000');
INSERT INTO "llm_calls" VALUES('l-2','gemini','m',0,1,NULL,10,3,'2026-01-02 09:25:30.500000');
CREATE TABLE part_types (
	id VARCHAR NOT NULL, 
	"key" VARCHAR NOT NULL, 
	unit VARCHAR NOT NULL, 
	label VARCHAR NOT NULL, 
	PRIMARY KEY (id), 
	UNIQUE ("key")
);
INSERT INTO "part_types" VALUES('00000000-0000-4000-8000-000000000001','video_watch','content_min','Video watch');
INSERT INTO "part_types" VALUES('00000000-0000-4000-8000-000000000002','read_theory','units','Read theory');
INSERT INTO "part_types" VALUES('00000000-0000-4000-8000-000000000003','handwrite_code','problems','Handwrite code');
INSERT INTO "part_types" VALUES('00000000-0000-4000-8000-000000000004','implement_code','problems','Implement code');
INSERT INTO "part_types" VALUES('00000000-0000-4000-8000-000000000005','practice_problem','problems','Practice problem');
INSERT INTO "part_types" VALUES('00000000-0000-4000-8000-000000000006','notes','pages','Notes');
INSERT INTO "part_types" VALUES('00000000-0000-4000-8000-000000000007','assignment','items','Assignment');
INSERT INTO "part_types" VALUES('00000000-0000-4000-8000-000000000008','project_coding','items','Project coding');
INSERT INTO "part_types" VALUES('00000000-0000-4000-8000-000000000009','other','items','Other');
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
INSERT INTO "predictions" VALUES('p-1','task-1','A','levelA-v2',45.0,30.0,67.5,1,'2026-01-02 09:00:00.000000');
CREATE TABLE sessions (
	id VARCHAR NOT NULL, 
	task_id VARCHAR NOT NULL, 
	start_at DATETIME NOT NULL, 
	end_at DATETIME, 
	end_reason VARCHAR, 
	PRIMARY KEY (id), 
	FOREIGN KEY(task_id) REFERENCES tasks (id)
);
INSERT INTO "sessions" VALUES('s-1','task-1','2026-01-02 09:00:00.000000','2026-01-02 09:25:30.500000','stop');
INSERT INTO "sessions" VALUES('s-2','task-3','2026-01-02 09:25:30.500000',NULL,NULL);
CREATE TABLE settings (
	"key" VARCHAR NOT NULL, 
	value_json JSON NOT NULL, 
	PRIMARY KEY ("key")
);
INSERT INTO "settings" VALUES('day_starts_at','"04:00"');
INSERT INTO "settings" VALUES('installed_at','"2026-01-01T12:00:00+00:00"');
INSERT INTO "settings" VALUES('observation_days',7);
INSERT INTO "settings" VALUES('shrinkage_k',3);
INSERT INTO "settings" VALUES('half_life_days',21.5);
INSERT INTO "settings" VALUES('observation_min_done',5);
INSERT INTO "settings" VALUES('transition_buffer_min',0);
INSERT INTO "settings" VALUES('idle_after_min','"10"');
INSERT INTO "settings" VALUES('last_seen_at','"2026-01-02T09:25:30.500000+00:00"');
INSERT INTO "settings" VALUES('activity_gap','{"from": null, "to": "2026-01-02T09:00:00+00:00"}');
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
INSERT INTO "task_parts" VALUES('tp-1','task-1','00000000-0000-4000-8000-000000000001',20.0,12.5,0);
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
	wall_min FLOAT, client_key VARCHAR, 
	PRIMARY KEY (id), 
	FOREIGN KEY(category_id) REFERENCES categories (id)
);
INSERT INTO "tasks" VALUES('task-1','=HYPERLINK(1), ढाई
line two "quoted"','-1 dhai ghante','00000000-0000-4000-8000-000000000010',30,'stopped','done',0,'new','chat','2026-01-02 09:00:00.000000','2026-01-02 09:00:00.000000','2026-01-02 09:25:30.500000',25.508333333333333,25.0,'card-1');
INSERT INTO "tasks" VALUES('task-2','ग्राफ़ 😀',NULL,NULL,NULL,'draft',NULL,1,NULL,'manual','2026-01-02 09:25:30.500000',NULL,NULL,NULL,NULL,NULL);
INSERT INTO "tasks" VALUES('task-3','@running','','00000000-0000-4000-8000-000000000010',45,'running',NULL,0,'familiar','manual','2026-01-02 09:25:30.500000','2026-01-02 09:25:30.500000',NULL,1.0e-05,10000000000000000.0,NULL);
CREATE UNIQUE INDEX ix_tasks_client_key ON tasks (client_key);
COMMIT;
