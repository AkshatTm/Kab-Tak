use std::collections::HashMap;

use kabtak_backend::llm::config::ProviderKeys;
use kabtak_backend::llm::vault::{Credential, CredentialStore, MemoryStore, vault_key};
use serde_json::{Value, json};

use crate::server::{Reply, Server};

const SECRET: &str = "gsk_very-secret-123";

fn put(server: &Server, body: Value) -> Reply {
    server.call("PUT", "/api/settings", Some(body))
}

fn text(reply: &Reply) -> String {
    String::from_utf8_lossy(&reply.body).into_owned()
}

fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

#[test]
fn a_saved_key_goes_to_the_vault_and_is_never_returned_or_stored_in_the_database() {
    let server = Server::new();
    let none = json!({"groq": false, "cerebras": false, "gemini": false});
    assert_eq!(server.get("/api/settings")["keys"], none);

    let reply = put(&server, json!({"keys": {"groq": format!("  {SECRET}\n")}}));
    assert_eq!(reply.status, 200);
    assert_eq!(reply.json()["keys"]["groq"], true);
    assert_eq!(reply.json()["keys"]["gemini"], false);
    assert!(!text(&reply).contains(SECRET));

    let stored = server.vault.read("GROQ_API_KEY@KabTak").unwrap().unwrap();
    assert_eq!(stored.user_name, "GROQ_API_KEY");
    assert_eq!(stored.blob, utf16(SECRET));
    assert_eq!(vault_key(&server.vault, "GROQ_API_KEY"), SECRET);

    let after = server.call("GET", "/api/settings", None);
    assert!(!text(&after).contains(SECRET));
    let export = server.call("GET", "/api/export", None);
    assert!(!text(&export).contains(SECRET));
}

#[test]
fn a_bad_key_is_refused_without_echoing_it_and_nothing_is_saved() {
    let server = Server::new();
    let long = "a".repeat(513);
    for bad in [
        json!({"keys": {"groq": ""}}),
        json!({"keys": {"groq": "   "}}),
        json!({"keys": {"groq": "has space-secret"}}),
        json!({"keys": {"groq": "secret\u{e9}"}}),
        json!({"keys": {"groq": long}}),
        json!({"keys": {"groq": 7}}),
        json!({"keys": {"openai": "sk-secret"}}),
        json!({"keys": "sk-secret"}),
        json!({"keys": {"gemini": "fine", "groq": ""}}),
    ] {
        let reply = put(&server, bad.clone());
        assert_eq!(reply.status, 422, "{bad}");
        assert!(!text(&reply).contains("secret"), "{}", text(&reply));
    }
    assert!(
        server
            .vault
            .read("GEMINI_API_KEY@KabTak")
            .unwrap()
            .is_none()
    );
    assert!(server.vault.read("GROQ_API_KEY@KabTak").unwrap().is_none());
}

#[test]
fn a_category_can_be_added_once() {
    let server = Server::new();
    let before = server.get("/api/categories").as_array().unwrap().len();
    assert_eq!(
        put(&server, json!({"new_category": "  Reading "})).status,
        200
    );
    let names = server.get("/api/categories");
    let names = names.as_array().unwrap();
    assert_eq!(names.len(), before + 1);
    assert!(names.iter().any(|c| c["name"] == "Reading"));
    let again = put(&server, json!({"new_category": "reading"}));
    assert_eq!(again.status, 422);
    assert_eq!(put(&server, json!({"new_category": " "})).status, 422);
    assert_eq!(
        server.get("/api/categories").as_array().unwrap().len(),
        before + 1
    );
}

#[test]
fn a_saved_key_is_seen_by_every_holder_of_the_keys_without_a_restart() {
    let keys = ProviderKeys::new(HashMap::new(), Box::new(MemoryStore::default()));
    let held = keys.clone();
    assert_eq!(held.get("GROQ_API_KEY"), "");
    keys.save("GROQ_API_KEY", SECRET).unwrap();
    assert_eq!(held.get("GROQ_API_KEY"), SECRET);
}

#[test]
fn an_older_service_entry_for_the_same_name_is_overwritten() {
    let vault = MemoryStore::default();
    vault
        .write("KabTak", "GROQ_API_KEY", &utf16("old"))
        .unwrap();
    let keys = ProviderKeys::new(HashMap::new(), Box::new(vault.clone()));
    keys.save("GROQ_API_KEY", SECRET).unwrap();
    assert_eq!(keys.get("GROQ_API_KEY"), SECRET);
    keys.save("GEMINI_API_KEY", "other").unwrap();
    assert_eq!(keys.get("GEMINI_API_KEY"), "other");
    assert_eq!(keys.get("GROQ_API_KEY"), SECRET);
}

struct Refuses;

impl CredentialStore for Refuses {
    fn read(&self, _: &str) -> Result<Option<Credential>, u32> {
        Ok(None)
    }

    fn write(&self, _: &str, _: &str, _: &[u8]) -> Result<(), u32> {
        Err(5)
    }
}

#[test]
fn a_refused_write_is_an_error_that_does_not_name_the_key() {
    let keys = ProviderKeys::new(HashMap::new(), Box::new(Refuses));
    let error = keys.save("GROQ_API_KEY", SECRET).unwrap_err().to_string();
    assert!(!error.contains(SECRET), "{error}");
    assert!(error.contains('5'), "{error}");
}
