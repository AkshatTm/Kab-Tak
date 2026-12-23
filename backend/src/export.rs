use std::borrow::Cow;
use std::io::{Cursor, Write};

use rusqlite::Connection;
use rusqlite::types::ValueRef;
use serde_json::{Map, Value};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::db::rows::TABLES;
use crate::pyjson::dumps;
use crate::time::{from_db, to_iso};
use crate::{Error, Result};

#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub name: String,
    pub columns: Vec<String>,
    pub rows: Vec<Map<String, Value>>,
}

const DATETIMES: [&str; 5] = [
    "created_at",
    "started_at",
    "stopped_at",
    "start_at",
    "end_at",
];
const BOOLEANS: [&str; 3] = ["tentative", "ok", "shown"];
const JSON: [&str; 4] = [
    "llm_output_json",
    "corrected_json",
    "value_json",
    "payload_json",
];
const FORMULA: [char; 11] = ['=', '+', '-', '@', '\t', '\r', '\n', '＝', '＋', '－', '＠'];

fn value_of(column: &str, value: ValueRef<'_>) -> Result<Value> {
    let bad = || Error::Internal(format!("cannot export column {column}"));
    Ok(match value {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(flag) if BOOLEANS.contains(&column) => (flag != 0).into(),
        ValueRef::Integer(whole) => whole.into(),
        ValueRef::Real(float) => float.into(),
        ValueRef::Text(_) => {
            let text = value.as_str().map_err(|_| bad())?;
            if DATETIMES.contains(&column) {
                to_iso(from_db(text).ok_or_else(bad)?).into()
            } else if JSON.contains(&column) {
                serde_json::from_str(text)?
            } else {
                text.into()
            }
        }
        ValueRef::Blob(_) => return Err(bad()),
    })
}

pub fn read_tables(conn: &Connection) -> Result<Vec<Table>> {
    TABLES
        .iter()
        .map(|name| {
            let mut statement = conn.prepare(&format!("SELECT * FROM {name}"))?;
            let columns: Vec<String> = statement.column_names().map(str::to_owned).collect();
            let mut found = statement.query([])?;
            let mut rows = Vec::new();
            while let Some(row) = found.next()? {
                let mut map = Map::new();
                for (index, column) in columns.iter().enumerate() {
                    map.insert(column.clone(), value_of(column, row.get_ref(index)?)?);
                }
                rows.push(map);
            }
            Ok(Table {
                name: (*name).to_owned(),
                columns,
                rows,
            })
        })
        .collect()
}

pub fn to_json(tables: &[Table]) -> Result<Vec<u8>> {
    let data: Map<String, Value> = tables
        .iter()
        .map(|table| {
            let rows = table.rows.iter().cloned().map(Value::Object).collect();
            (table.name.clone(), Value::Array(rows))
        })
        .collect();
    Ok(dumps(&Value::Object(data)).into_bytes())
}

pub fn safe_cell(value: &str) -> Cow<'_, str> {
    if value.starts_with(FORMULA) {
        Cow::Owned(format!("'{value}"))
    } else {
        Cow::Borrowed(value)
    }
}

fn cell(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::String(text) => safe_cell(text).into_owned(),
        _ => dumps(value),
    }
}

fn to_csv(table: &Table) -> Result<Vec<u8>> {
    let failed = |error: csv::Error| Error::Internal(error.to_string());
    let mut writer = csv::WriterBuilder::new()
        .terminator(csv::Terminator::CRLF)
        .from_writer("\u{feff}".as_bytes().to_vec());
    writer.write_record(&table.columns).map_err(failed)?;
    for row in &table.rows {
        let cells = table
            .columns
            .iter()
            .map(|c| row.get(c).map(cell).unwrap_or_default());
        writer.write_record(cells).map_err(failed)?;
    }
    writer
        .into_inner()
        .map_err(|error| Error::Internal(error.to_string()))
}

pub fn to_csv_zip(tables: &[Table]) -> Result<Vec<u8>> {
    let failed = |error: zip::result::ZipError| Error::Internal(error.to_string());
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    for table in tables {
        archive
            .start_file(format!("{}.csv", table.name), options)
            .map_err(failed)?;
        archive.write_all(&to_csv(table)?)?;
    }
    Ok(archive.finish().map_err(failed)?.into_inner())
}
