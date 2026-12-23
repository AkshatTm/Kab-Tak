use std::borrow::Cow;

use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::Result;

#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub name: String,
    pub columns: Vec<String>,
    pub rows: Vec<Map<String, Value>>,
}

pub fn read_tables(conn: &Connection) -> Result<Vec<Table>> {
    todo!()
}

pub fn to_json(tables: &[Table]) -> Result<Vec<u8>> {
    todo!()
}

pub fn safe_cell(value: &str) -> Cow<'_, str> {
    todo!()
}

pub fn to_csv_zip(tables: &[Table]) -> Result<Vec<u8>> {
    todo!()
}
