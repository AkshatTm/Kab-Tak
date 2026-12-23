pub const SERVICE: &str = "KabTak";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Credential {
    pub user_name: String,
    pub blob: Vec<u8>,
}

pub trait CredentialStore: Send + Sync {
    fn read(&self, target: &str) -> std::result::Result<Option<Credential>, u32>;
}

pub struct SystemStore;

impl CredentialStore for SystemStore {
    fn read(&self, target: &str) -> std::result::Result<Option<Credential>, u32> {
        todo!()
    }
}

pub fn vault_key(store: &dyn CredentialStore, name: &str) -> String {
    todo!()
}
