use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use kabtak_backend::llm::config::ProviderKeys;
use kabtak_backend::llm::vault::{Credential, CredentialStore, SystemStore, vault_key};

const SECRET: &str = "sk-very-secret";

#[derive(Clone, Default)]
struct FakeStore {
    entries: HashMap<String, Result<Credential, u32>>,
    reads: Arc<Mutex<Vec<String>>>,
}

impl CredentialStore for FakeStore {
    fn read(&self, target: &str) -> Result<Option<Credential>, u32> {
        self.reads.lock().unwrap().push(target.to_owned());
        self.entries.get(target).cloned().transpose()
    }
}

fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn store(entries: &[(&str, &str, Vec<u8>)]) -> FakeStore {
    FakeStore {
        entries: entries
            .iter()
            .map(|(target, user_name, blob)| {
                let credential = Credential {
                    user_name: user_name.to_string(),
                    blob: blob.clone(),
                };
                (target.to_string(), Ok(credential))
            })
            .collect(),
        ..FakeStore::default()
    }
}

#[test]
fn the_service_entry_is_used_when_the_user_name_matches() {
    let store = store(&[("KabTak", "GROQ_API_KEY", utf16(SECRET))]);
    assert_eq!(vault_key(&store, "GROQ_API_KEY"), SECRET);
    assert_eq!(*store.reads.lock().unwrap(), ["KabTak"]);
}

#[test]
fn another_user_name_means_the_compound_entry() {
    let store = store(&[
        ("KabTak", "GEMINI_API_KEY", utf16("other")),
        ("GROQ_API_KEY@KabTak", "GROQ_API_KEY", utf16(" spaced \n")),
    ]);
    assert_eq!(vault_key(&store, "GROQ_API_KEY"), "spaced");
    assert_eq!(
        *store.reads.lock().unwrap(),
        ["KabTak", "GROQ_API_KEY@KabTak"]
    );
}

#[test]
fn a_blob_that_is_not_utf16_is_read_as_utf8() {
    let store = store(&[("KabTak", "K", b"abc".to_vec())]);
    assert_eq!(vault_key(&store, "K"), "abc");
}

#[test]
fn missing_or_broken_entries_are_empty() {
    assert_eq!(vault_key(&FakeStore::default(), "GROQ_API_KEY"), "");
    let mut broken = FakeStore::default();
    broken.entries.insert("KabTak".into(), Err(5));
    assert_eq!(vault_key(&broken, "GROQ_API_KEY"), "");
}

#[test]
fn env_wins_over_the_vault_unless_blank() {
    let vault = store(&[("KabTak", "GROQ_API_KEY", utf16(" from-vault "))]);
    let env = |value: &str| HashMap::from([("GROQ_API_KEY".to_owned(), value.to_owned())]);
    let keys = ProviderKeys::new(env(" from-env "), Box::new(vault.clone()));
    assert_eq!(keys.get("GROQ_API_KEY"), "from-env");
    assert!(vault.reads.lock().unwrap().is_empty());
    let keys = ProviderKeys::new(env("  "), Box::new(vault));
    assert_eq!(keys.get("GROQ_API_KEY"), "from-vault");
}

#[test]
fn the_system_store_reports_a_missing_target_as_none() {
    assert_eq!(
        SystemStore.read("kabtak-test-target-that-does-not-exist"),
        Ok(None)
    );
}
