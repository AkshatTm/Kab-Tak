use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::Utc;
use rusqlite::backup::Backup;
use rusqlite::{Connection, Transaction};

use crate::db::rows::{self, Category, PartType};
use crate::db::transaction;
use crate::time::{to_iso, truncate};
use crate::{Error, Result};

pub struct Migration {
    pub revision: &'static str,
    pub sql: &'static str,
    pub seed: Option<fn(&Transaction) -> Result<()>>,
}

pub const MIGRATIONS: &[Migration] = &[
    Migration {
        revision: "0001",
        sql: include_str!("../../migrations/0001_initial.sql"),
        seed: Some(seed),
    },
    Migration {
        revision: "0002",
        sql: include_str!("../../migrations/0002_task_client_key.sql"),
        seed: None,
    },
];

const VERSION_TABLE: &str = "CREATE TABLE alembic_version (\n\tversion_num VARCHAR(32) NOT NULL, \n\tCONSTRAINT alembic_version_pkc PRIMARY KEY (version_num)\n)";

const PART_TYPES: [(&str, &str); 9] = [
    ("video_watch", "content_min"),
    ("read_theory", "units"),
    ("handwrite_code", "problems"),
    ("implement_code", "problems"),
    ("practice_problem", "problems"),
    ("notes", "pages"),
    ("assignment", "items"),
    ("project_coding", "items"),
    ("other", "items"),
];

const CATEGORIES: [&str; 5] = [
    "DSA",
    "Theory subject",
    "Assignment",
    "Project coding",
    "Admin",
];

fn label(key: &str) -> String {
    let spaced = key.replace('_', " ");
    let mut chars = spaced.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

fn seed(tx: &Transaction) -> Result<()> {
    let now = truncate(Utc::now());
    for (key, unit) in PART_TYPES {
        PartType {
            id: rows::new_id(),
            key: key.into(),
            unit: unit.into(),
            label: label(key),
        }
        .insert(tx)?;
    }
    for name in CATEGORIES {
        Category {
            id: rows::new_id(),
            name: name.into(),
            parent_id: None,
            created_at: now,
        }
        .insert(tx)?;
    }
    rows::put_setting(tx, "day_starts_at", &"04:00".into())?;
    rows::put_setting(tx, "installed_at", &to_iso(now).into())
}

pub fn upgrade_with_backup(path: &Path) -> Result<()> {
    upgrade(path, MIGRATIONS)
}

pub fn upgrade(path: &Path, migrations: &[Migration]) -> Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    let mut conn = Connection::open(path)?;
    conn.busy_timeout(Duration::from_millis(5000))?;
    conn.pragma_update(None, "foreign_keys", false)?;
    let current = revision(&conn, path, migrations)?;
    let done = match current {
        Some(index) => index + 1,
        None => 0,
    };
    let pending = &migrations[done..];
    if pending.is_empty() {
        return Ok(());
    }
    match current {
        None => transaction(&mut conn, |tx| {
            tx.execute_batch(
                VERSION_TABLE
                    .replacen("TABLE", "TABLE IF NOT EXISTS", 1)
                    .as_str(),
            )?;
            pending.iter().try_for_each(|m| apply(tx, m))
        }),
        Some(index) => {
            back_up(&conn, path, migrations[index].revision)?;
            pending
                .iter()
                .try_for_each(|m| transaction(&mut conn, |tx| apply(tx, m)))
        }
    }
}

fn apply(tx: &Transaction, migration: &Migration) -> Result<()> {
    tx.execute_batch(migration.sql)?;
    if let Some(seed) = migration.seed {
        seed(tx)?;
    }
    tx.execute("DELETE FROM alembic_version", [])?;
    tx.execute(
        "INSERT INTO alembic_version VALUES (?1)",
        [migration.revision],
    )?;
    Ok(())
}

fn revision(conn: &Connection, path: &Path, migrations: &[Migration]) -> Result<Option<usize>> {
    let tables: Vec<String> = conn
        .prepare(
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
        )?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let stored: Option<String> = if tables.iter().any(|t| t == "alembic_version") {
        let mut statement = conn.prepare("SELECT version_num FROM alembic_version")?;
        let mut found = statement.query_map([], |row| row.get(0))?;
        found.next().transpose()?
    } else {
        None
    };
    let refuse = |why: String| {
        Error::Internal(format!(
            "the database {} {why}; it was left untouched",
            path.display()
        ))
    };
    match stored {
        Some(found) => migrations
            .iter()
            .position(|m| m.revision == found)
            .map(Some)
            .ok_or_else(|| {
                refuse(format!(
                    "has schema revision {found}, which this version does not know"
                ))
            }),
        None if tables.iter().all(|t| t == "alembic_version") => Ok(None),
        None => Err(refuse("has tables but no schema revision".into())),
    }
}

fn suffixed(path: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(suffix);
    name.into()
}

fn back_up(conn: &Connection, path: &Path, revision: &str) -> Result<()> {
    let backup = suffixed(path, &format!(".bak-{revision}"));
    if backup.exists() {
        return Ok(());
    }
    let part = suffixed(&backup, ".tmp");
    if part.exists() {
        fs::remove_file(&part)?;
    }
    let mut copy = Connection::open(&part)?;
    Backup::new(conn, &mut copy)?.run_to_completion(1000, Duration::ZERO, None)?;
    copy.close().map_err(|(_, error)| error)?;
    fs::rename(&part, &backup)?;
    Ok(())
}
