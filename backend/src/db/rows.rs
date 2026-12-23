use chrono::{DateTime, Utc};
use rusqlite::types::{FromSqlError, FromSqlResult, Value as Sql, ValueRef};
use rusqlite::{Connection, OptionalExtension, params_from_iter};
use serde_json::Value;

use crate::Result;
use crate::pyjson::dumps_ascii;
use crate::time::{from_db, to_db};

trait Field: Sized {
    fn to_sql(&self) -> Sql;
    fn from_sql(value: ValueRef<'_>) -> FromSqlResult<Self>;
}

impl Field for String {
    fn to_sql(&self) -> Sql {
        Sql::Text(self.clone())
    }

    fn from_sql(value: ValueRef<'_>) -> FromSqlResult<Self> {
        value.as_str().map(str::to_owned)
    }
}

impl Field for i64 {
    fn to_sql(&self) -> Sql {
        Sql::Integer(*self)
    }

    fn from_sql(value: ValueRef<'_>) -> FromSqlResult<Self> {
        value.as_i64()
    }
}

impl Field for f64 {
    fn to_sql(&self) -> Sql {
        Sql::Real(*self)
    }

    fn from_sql(value: ValueRef<'_>) -> FromSqlResult<Self> {
        match value {
            ValueRef::Integer(whole) => Ok(whole as f64),
            _ => value.as_f64(),
        }
    }
}

impl Field for bool {
    fn to_sql(&self) -> Sql {
        Sql::Integer((*self).into())
    }

    fn from_sql(value: ValueRef<'_>) -> FromSqlResult<Self> {
        value.as_i64().map(|flag| flag != 0)
    }
}

impl Field for DateTime<Utc> {
    fn to_sql(&self) -> Sql {
        Sql::Text(to_db(*self))
    }

    fn from_sql(value: ValueRef<'_>) -> FromSqlResult<Self> {
        from_db(value.as_str()?).ok_or(FromSqlError::InvalidType)
    }
}

impl Field for Value {
    fn to_sql(&self) -> Sql {
        Sql::Text(dumps_ascii(self))
    }

    fn from_sql(value: ValueRef<'_>) -> FromSqlResult<Self> {
        match value {
            ValueRef::Null => Ok(Value::Null),
            ValueRef::Integer(whole) => Ok(whole.into()),
            ValueRef::Real(float) => Ok(float.into()),
            _ => serde_json::from_str(value.as_str()?)
                .map_err(|error| FromSqlError::Other(error.into())),
        }
    }
}

impl<T: Field> Field for Option<T> {
    fn to_sql(&self) -> Sql {
        self.as_ref().map_or(Sql::Null, Field::to_sql)
    }

    fn from_sql(value: ValueRef<'_>) -> FromSqlResult<Self> {
        match value {
            ValueRef::Null => Ok(None),
            _ => T::from_sql(value).map(Some),
        }
    }
}

fn quoted(columns: &[&str]) -> Vec<String> {
    columns.iter().map(|c| format!("\"{c}\"")).collect()
}

fn column<T: Field>(row: &rusqlite::Row<'_>, index: usize) -> rusqlite::Result<T> {
    let value = row.get_ref(index)?;
    T::from_sql(value).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(index, value.data_type(), Box::new(error))
    })
}

pub const TABLES: [&str; 10] = [
    "categories",
    "corrections",
    "llm_calls",
    "part_types",
    "settings",
    "tasks",
    "events",
    "predictions",
    "sessions",
    "task_parts",
];

macro_rules! table {
    ($name:ident, $table:literal, { $($field:ident : $kind:ty => $column:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, PartialEq)]
        pub struct $name {
            $(pub $field: $kind),+
        }

        impl $name {
            pub const TABLE: &'static str = $table;
            pub const COLUMNS: &'static [&'static str] = &[$($column),+];

            fn values(&self) -> Vec<Sql> {
                vec![$(Field::to_sql(&self.$field)),+]
            }

            fn from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
                let mut index = 0..;
                Ok(Self {
                    $($field: column(row, index.next().unwrap_or_default())?),+
                })
            }

            pub fn insert(&self, conn: &Connection) -> Result<()> {
                let marks = vec!["?"; Self::COLUMNS.len()].join(", ");
                let sql = format!(
                    "INSERT INTO {} ({}) VALUES ({marks})",
                    Self::TABLE,
                    quoted(Self::COLUMNS).join(", ")
                );
                conn.execute(&sql, params_from_iter(self.values()))?;
                Ok(())
            }

            pub fn update(&self, conn: &Connection) -> Result<()> {
                let sets: Vec<String> = quoted(Self::COLUMNS)
                    .into_iter()
                    .map(|c| format!("{c} = ?"))
                    .collect();
                let sql = format!("UPDATE {} SET {} WHERE id = ?", Self::TABLE, sets.join(", "));
                let mut values = self.values();
                values.push(Sql::Text(self.id.clone()));
                conn.execute(&sql, params_from_iter(values))?;
                Ok(())
            }

            pub fn delete(&self, conn: &Connection) -> Result<()> {
                let sql = format!("DELETE FROM {} WHERE id = ?1", Self::TABLE);
                conn.execute(&sql, [&self.id])?;
                Ok(())
            }

            pub fn get(conn: &Connection, id: &str) -> Result<Option<Self>> {
                Ok(Self::select(conn, "WHERE id = ?1", [id])?.pop())
            }

            pub fn select(
                conn: &Connection,
                tail: &str,
                params: impl rusqlite::Params,
            ) -> Result<Vec<Self>> {
                let sql = format!(
                    "SELECT {} FROM {} {tail}",
                    quoted(Self::COLUMNS)
                        .iter()
                        .map(|c| format!("{}.{c}", Self::TABLE))
                        .collect::<Vec<_>>()
                        .join(", "),
                    Self::TABLE
                );
                let mut statement = conn.prepare(&sql)?;
                let found = statement.query_map(params, Self::from_row)?;
                Ok(found.collect::<rusqlite::Result<_>>()?)
            }
        }
    };
}

table!(Category, "categories", {
    id: String => "id", name: String => "name", parent_id: Option<String> => "parent_id",
    created_at: DateTime<Utc> => "created_at",
});
table!(PartType, "part_types", {
    id: String => "id", key: String => "key", unit: String => "unit", label: String => "label",
});
table!(Task, "tasks", {
    id: String => "id", title: String => "title", raw_text: Option<String> => "raw_text",
    category_id: Option<String> => "category_id", estimate_min: Option<i64> => "estimate_min",
    status: String => "status", outcome: Option<String> => "outcome", tentative: bool => "tentative",
    familiarity: Option<String> => "familiarity", source: String => "source",
    created_at: DateTime<Utc> => "created_at", started_at: Option<DateTime<Utc>> => "started_at",
    stopped_at: Option<DateTime<Utc>> => "stopped_at", active_min: Option<f64> => "active_min",
    wall_min: Option<f64> => "wall_min", client_key: Option<String> => "client_key",
});
table!(TaskPart, "task_parts", {
    id: String => "id", task_id: String => "task_id", part_type_id: String => "part_type_id",
    planned_qty: f64 => "planned_qty", completed_qty: Option<f64> => "completed_qty",
    order: i64 => "order",
});
table!(Session, "sessions", {
    id: String => "id", task_id: String => "task_id", start_at: DateTime<Utc> => "start_at",
    end_at: Option<DateTime<Utc>> => "end_at", end_reason: Option<String> => "end_reason",
});
table!(Prediction, "predictions", {
    id: String => "id", task_id: String => "task_id", model_level: String => "model_level",
    model_version: String => "model_version", point_min: f64 => "point_min",
    low_min: f64 => "low_min", high_min: f64 => "high_min", shown: bool => "shown",
    created_at: DateTime<Utc> => "created_at",
});
table!(Correction, "corrections", {
    id: String => "id", raw_text: String => "raw_text", llm_output_json: Value => "llm_output_json",
    corrected_json: Value => "corrected_json", created_at: DateTime<Utc> => "created_at",
});
table!(LlmCall, "llm_calls", {
    id: String => "id", provider: String => "provider", model: String => "model",
    latency_ms: i64 => "latency_ms", ok: bool => "ok", error: Option<String> => "error",
    prompt_tokens: Option<i64> => "prompt_tokens", completion_tokens: Option<i64> => "completion_tokens",
    created_at: DateTime<Utc> => "created_at",
});
table!(Event, "events", {
    id: String => "id", task_id: Option<String> => "task_id", kind: String => "type",
    payload_json: Value => "payload_json", created_at: DateTime<Utc> => "created_at",
});

pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

pub fn get_setting(conn: &Connection, key: &str) -> Result<Option<Value>> {
    let found = conn
        .query_row(
            "SELECT value_json FROM settings WHERE key = ?1",
            [key],
            |row| column(row, 0),
        )
        .optional()?;
    Ok(found)
}

pub fn put_setting(conn: &Connection, key: &str, value: &Value) -> Result<()> {
    conn.execute(
        "INSERT INTO settings (key, value_json) VALUES (?1, ?2)
         ON CONFLICT (key) DO UPDATE SET value_json = excluded.value_json",
        [key, &dumps_ascii(value)],
    )?;
    Ok(())
}

pub fn delete_setting(conn: &Connection, key: &str) -> Result<()> {
    conn.execute("DELETE FROM settings WHERE key = ?1", [key])?;
    Ok(())
}

pub fn parts_of(conn: &Connection, task_id: &str) -> Result<Vec<TaskPart>> {
    TaskPart::select(conn, "WHERE task_id = ?1 ORDER BY \"order\"", [task_id])
}

pub fn sessions_of(conn: &Connection, task_id: &str) -> Result<Vec<Session>> {
    Session::select(conn, "WHERE task_id = ?1 ORDER BY start_at", [task_id])
}

pub fn add_event(
    conn: &Connection,
    task_id: &str,
    kind: &str,
    now: DateTime<Utc>,
    payload: Value,
) -> Result<()> {
    Event {
        id: new_id(),
        task_id: Some(task_id.into()),
        kind: kind.into(),
        payload_json: payload,
        created_at: now,
    }
    .insert(conn)
}
