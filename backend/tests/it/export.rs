use std::io::{Cursor, Read};

use kabtak_backend::export::{read_tables, safe_cell, to_csv_zip, to_json};
use rusqlite::Connection;

const DUMP: &str = include_str!("../golden/alembic_0002.sql");

fn golden_db() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(DUMP).unwrap();
    conn
}

fn unzip(body: Vec<u8>) -> Vec<(String, String)> {
    let mut archive = zip::ZipArchive::new(Cursor::new(body)).unwrap();
    (0..archive.len())
        .map(|i| {
            let mut file = archive.by_index(i).unwrap();
            let mut text = String::new();
            file.read_to_string(&mut text).unwrap();
            (file.name().unwrap().into_owned(), text)
        })
        .collect()
}

#[test]
fn json_matches_golden() {
    let body = to_json(&read_tables(&golden_db()).unwrap()).unwrap();
    assert_eq!(
        String::from_utf8(body).unwrap(),
        include_str!("../golden/export.json")
    );
}

#[test]
fn csv_matches_golden() {
    let body = to_csv_zip(&read_tables(&golden_db()).unwrap()).unwrap();
    let expected: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(include_str!("../golden/export_csv.json")).unwrap();
    let files = unzip(body);
    assert_eq!(
        files.iter().map(|f| &f.0).collect::<Vec<_>>(),
        expected.keys().collect::<Vec<_>>()
    );
    for (name, text) in files {
        assert_eq!(text, expected[&name].as_str().unwrap(), "{name}");
    }
}

#[test]
fn formula_text_is_defused() {
    for text in [
        "=1", "+1", "-1", "@a", "\t=1", "\r=1", "\n=1", "＝1", "＋1", "－1", "＠a",
    ] {
        assert_eq!(safe_cell(text), format!("'{text}"));
    }
}

#[test]
fn plain_text_is_untouched() {
    for text in ["", "a=b", "1.5"] {
        assert_eq!(safe_cell(text), text);
    }
}
