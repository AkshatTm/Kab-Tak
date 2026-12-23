use std::fs;
use std::path::Path;

use kabtak_backend::db::migrate::{MIGRATIONS, Migration, upgrade, upgrade_with_backup};
use kabtak_backend::db::rows::{self, TABLES};
use kabtak_backend::db::{Db, path_from_url};
use kabtak_backend::time::from_iso;
use rusqlite::Connection;

fn step(revision: &'static str, sql: &'static str) -> Migration {
    Migration {
        revision,
        sql,
        seed: None,
    }
}

fn r1() -> Vec<Migration> {
    vec![step("r1", "CREATE TABLE a (x INT)")]
}

fn r2() -> Vec<Migration> {
    vec![
        step("r1", "CREATE TABLE a (x INT)"),
        step("r2", "CREATE TABLE b (y INT)"),
    ]
}

fn strings(path: &Path, sql: &str) -> Vec<String> {
    let conn = Connection::open(path).unwrap();
    let mut statement = conn.prepare(sql).unwrap();
    let found = statement.query_map([], |row| row.get(0)).unwrap();
    found.map(Result::unwrap).collect()
}

fn backups(dir: &Path) -> usize {
    fs::read_dir(dir)
        .unwrap()
        .filter(|entry| {
            let name = entry.as_ref().unwrap().file_name();
            name.to_string_lossy().contains(".bak-")
        })
        .count()
}

#[test]
fn fresh_upgrade_creates_tables_and_seeds() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested").join("data.db");
    upgrade_with_backup(&path).unwrap();
    let names = strings(&path, "SELECT name FROM sqlite_master WHERE type='table'");
    for table in TABLES {
        assert!(names.iter().any(|name| name == table), "{table}");
    }
    assert_eq!(strings(&path, "SELECT id FROM part_types").len(), 9);
    assert_eq!(strings(&path, "SELECT id FROM categories").len(), 5);
    assert_eq!(
        strings(&path, "SELECT version_num FROM alembic_version"),
        ["0002"]
    );
    let db = Db::open(&path).unwrap();
    db.read(|conn| {
        assert_eq!(
            rows::get_setting(conn, "day_starts_at")?,
            Some("04:00".into())
        );
        let installed = rows::get_setting(conn, "installed_at")?.unwrap();
        assert!(from_iso(installed.as_str().unwrap()).is_some());
        Ok(())
    })
    .unwrap();
    assert_eq!(backups(path.parent().unwrap()), 0);
}

#[test]
fn second_upgrade_is_noop_without_backup() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.db");
    upgrade_with_backup(&path).unwrap();
    upgrade_with_backup(&path).unwrap();
    assert_eq!(backups(dir.path()), 0);
    assert_eq!(strings(&path, "SELECT id FROM categories").len(), 5);
}

#[test]
fn empty_file_is_initialised() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.db");
    fs::write(&path, b"").unwrap();
    upgrade_with_backup(&path).unwrap();
    assert_eq!(strings(&path, "SELECT id FROM categories").len(), 5);
}

#[test]
fn a_known_older_database_is_backed_up_and_migrated() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.db");
    upgrade(&path, &MIGRATIONS[..1]).unwrap();
    upgrade_with_backup(&path).unwrap();
    assert!(dir.path().join("data.db.bak-0001").exists());
    assert_eq!(
        strings(&path, "SELECT version_num FROM alembic_version"),
        ["0002"]
    );
}

#[test]
fn backup_before_upgrade() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.db");
    upgrade(&path, &r1()).unwrap();
    Connection::open(&path)
        .unwrap()
        .execute("INSERT INTO a VALUES (7)", [])
        .unwrap();
    upgrade(&path, &r2()).unwrap();
    let bak = dir.path().join("data.db.bak-r1");
    assert_eq!(strings(&bak, "SELECT CAST(x AS TEXT) FROM a"), ["7"]);
    assert!(strings(&bak, "SELECT name FROM sqlite_master WHERE name='b'").is_empty());
    assert_eq!(
        strings(&path, "SELECT version_num FROM alembic_version"),
        ["r2"]
    );
}

#[test]
fn existing_backup_is_never_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.db");
    upgrade(&path, &r1()).unwrap();
    fs::write(dir.path().join("data.db.bak-r1"), b"clean copy").unwrap();
    upgrade(&path, &r2()).unwrap();
    assert_eq!(
        fs::read(dir.path().join("data.db.bak-r1")).unwrap(),
        b"clean copy"
    );
}

#[test]
fn an_interrupted_backup_is_not_trusted_later() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.db");
    upgrade(&path, &r1()).unwrap();
    fs::write(dir.path().join("data.db.bak-r1.tmp"), b"half a copy").unwrap();
    upgrade(&path, &r2()).unwrap();
    let bak = dir.path().join("data.db.bak-r1");
    assert_eq!(
        strings(&bak, "SELECT name FROM sqlite_master WHERE name='a'"),
        ["a"]
    );
}

#[test]
fn unknown_revisions_and_foreign_tables_are_refused_untouched() {
    let dir = tempfile::tempdir().unwrap();
    for sql in [
        "CREATE TABLE alembic_version (version_num VARCHAR(32)); INSERT INTO alembic_version VALUES ('9999')",
        "CREATE TABLE something (x INT)",
    ] {
        let path = dir.path().join("data.db");
        Connection::open(&path).unwrap().execute_batch(sql).unwrap();
        let before = fs::read(&path).unwrap();
        let error = upgrade_with_backup(&path).unwrap_err().to_string();
        assert!(error.contains("left untouched"), "{error}");
        assert_eq!(fs::read(&path).unwrap(), before);
        assert_eq!(backups(dir.path()), 0);
        fs::remove_file(&path).unwrap();
    }
}

#[test]
fn a_failed_migration_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.db");
    upgrade(&path, &r1()).unwrap();
    let broken = [
        r1().remove(0),
        step("r2", "CREATE TABLE b (y INT); nonsense"),
    ];
    assert!(upgrade(&path, &broken).is_err());
    assert!(strings(&path, "SELECT name FROM sqlite_master WHERE name='b'").is_empty());
    assert_eq!(
        strings(&path, "SELECT version_num FROM alembic_version"),
        ["r1"]
    );
}

#[test]
fn rebuilding_a_parent_table_survives_foreign_keys() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.db");
    let first = || {
        step(
            "r1",
            "CREATE TABLE parent (id INTEGER PRIMARY KEY);
             CREATE TABLE child (id INTEGER PRIMARY KEY, p INTEGER REFERENCES parent(id) ON DELETE CASCADE);
             INSERT INTO parent VALUES (1);
             INSERT INTO child VALUES (1, 1)",
        )
    };
    upgrade(&path, &[first()]).unwrap();
    let rebuild = step(
        "r2",
        "CREATE TABLE p2 (id INTEGER PRIMARY KEY, note TEXT);
         INSERT INTO p2 (id) SELECT id FROM parent;
         DROP TABLE parent;
         ALTER TABLE p2 RENAME TO parent",
    );
    upgrade(&path, &[first(), rebuild]).unwrap();
    assert_eq!(strings(&path, "SELECT CAST(p AS TEXT) FROM child"), ["1"]);
}

#[test]
fn pragmas() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(&dir.path().join("p.db")).unwrap();
    db.read(|conn| {
        let on: i64 = conn.query_row("PRAGMA foreign_keys", [], |r| r.get(0))?;
        let mode: String = conn.query_row("PRAGMA journal_mode", [], |r| r.get(0))?;
        let busy: i64 = conn.query_row("PRAGMA busy_timeout", [], |r| r.get(0))?;
        assert_eq!((on, mode.as_str(), busy), (1, "wal", 5000));
        Ok(())
    })
    .unwrap();
    assert!(db.check());
}

#[test]
fn row_columns_match_the_migrated_schema() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.db");
    upgrade_with_backup(&path).unwrap();
    let declared: [(&str, &[&str]); 9] = [
        ("categories", rows::Category::COLUMNS),
        ("part_types", rows::PartType::COLUMNS),
        ("tasks", rows::Task::COLUMNS),
        ("task_parts", rows::TaskPart::COLUMNS),
        ("sessions", rows::Session::COLUMNS),
        ("predictions", rows::Prediction::COLUMNS),
        ("corrections", rows::Correction::COLUMNS),
        ("llm_calls", rows::LlmCall::COLUMNS),
        ("events", rows::Event::COLUMNS),
    ];
    for (table, columns) in declared {
        let found = strings(
            &path,
            &format!("SELECT name FROM pragma_table_info('{table}')"),
        );
        assert_eq!(found, columns, "{table}");
    }
}

#[test]
fn the_golden_alembic_schema_matches() {
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/alembic_0002.sql");
    let Ok(sql) = fs::read_to_string(golden) else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.db");
    upgrade_with_backup(&path).unwrap();
    for created in strings(&path, "SELECT sql FROM sqlite_master WHERE sql IS NOT NULL") {
        assert!(sql.replace("\r\n", "\n").contains(&created), "{created}");
    }
}

#[test]
fn sqlite_urls_are_still_accepted() {
    assert_eq!(
        path_from_url("sqlite:///C:/a/b.db").unwrap(),
        Path::new("C:/a/b.db")
    );
    assert!(path_from_url("postgres://x").is_err());
}

#[test]
fn golden_python_databases_open_and_keep_their_rows() {
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    for (file, backup) in [("alembic_0001.sql", true), ("alembic_0002.sql", false)] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.db");
        let sql = fs::read_to_string(golden.join(file)).unwrap();
        Connection::open(&path)
            .unwrap()
            .execute_batch(&sql)
            .unwrap();
        let count = "SELECT id FROM tasks";
        let before = strings(&path, count);
        assert!(!before.is_empty());
        let db = Db::open(&path).unwrap();
        db.read(|conn| {
            assert_eq!(rows::Task::select(conn, "", [])?.len(), before.len());
            rows::TaskPart::select(conn, "", [])?;
            rows::Session::select(conn, "", [])?;
            rows::Prediction::select(conn, "", [])?;
            rows::Correction::select(conn, "", [])?;
            rows::LlmCall::select(conn, "", [])?;
            rows::Event::select(conn, "", [])?;
            rows::Category::select(conn, "", [])?;
            for key in strings(&path, "SELECT key FROM settings") {
                assert!(rows::get_setting(conn, &key)?.is_some());
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(backups(dir.path()) == 1, backup, "{file}");
    }
}
