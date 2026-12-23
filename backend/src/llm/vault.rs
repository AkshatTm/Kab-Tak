use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

pub const SERVICE: &str = "KabTak";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Credential {
    pub user_name: String,
    pub blob: Vec<u8>,
}

pub trait CredentialStore: Send + Sync {
    fn read(&self, target: &str) -> std::result::Result<Option<Credential>, u32>;

    fn write(&self, _target: &str, _user_name: &str, _blob: &[u8]) -> std::result::Result<(), u32> {
        Err(NOT_SUPPORTED)
    }
}

const NOT_SUPPORTED: u32 = 50;

#[derive(Clone, Default)]
pub struct MemoryStore(Arc<Mutex<HashMap<String, Credential>>>);

impl CredentialStore for MemoryStore {
    fn read(&self, target: &str) -> std::result::Result<Option<Credential>, u32> {
        let entries = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(entries.get(target).cloned())
    }

    fn write(&self, target: &str, user_name: &str, blob: &[u8]) -> std::result::Result<(), u32> {
        let credential = Credential {
            user_name: user_name.to_owned(),
            blob: blob.to_vec(),
        };
        let mut entries = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        entries.insert(target.to_owned(), credential);
        Ok(())
    }
}

pub struct SystemStore;

#[cfg(windows)]
impl CredentialStore for SystemStore {
    fn read(&self, target: &str) -> std::result::Result<Option<Credential>, u32> {
        use windows_sys::Win32::Foundation::{ERROR_NOT_FOUND, GetLastError};
        use windows_sys::Win32::Security::Credentials::{
            CRED_TYPE_GENERIC, CREDENTIALW, CredFree, CredReadW,
        };

        let target: Vec<u16> = target.encode_utf16().chain([0]).collect();
        let mut found: *mut CREDENTIALW = std::ptr::null_mut();
        unsafe {
            if CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut found) == 0 {
                return match GetLastError() {
                    ERROR_NOT_FOUND => Ok(None),
                    code => Err(code),
                };
            }
            let entry = &*found;
            let mut length = 0;
            while !entry.UserName.is_null() && *entry.UserName.add(length) != 0 {
                length += 1;
            }
            let user_name = if length == 0 {
                String::new()
            } else {
                String::from_utf16_lossy(std::slice::from_raw_parts(entry.UserName, length))
            };
            let blob = if entry.CredentialBlob.is_null() {
                Vec::new()
            } else {
                std::slice::from_raw_parts(entry.CredentialBlob, entry.CredentialBlobSize as usize)
                    .to_vec()
            };
            CredFree(found.cast());
            Ok(Some(Credential { user_name, blob }))
        }
    }

    fn write(&self, target: &str, user_name: &str, blob: &[u8]) -> std::result::Result<(), u32> {
        use windows_sys::Win32::Foundation::GetLastError;
        use windows_sys::Win32::Security::Credentials::{
            CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredWriteW,
        };

        let mut target: Vec<u16> = target.encode_utf16().chain([0]).collect();
        let mut user_name: Vec<u16> = user_name.encode_utf16().chain([0]).collect();
        let size = u32::try_from(blob.len()).map_err(|_| NOT_SUPPORTED)?;
        unsafe {
            let mut entry: CREDENTIALW = std::mem::zeroed();
            entry.Type = CRED_TYPE_GENERIC;
            entry.TargetName = target.as_mut_ptr();
            entry.UserName = user_name.as_mut_ptr();
            entry.CredentialBlob = blob.as_ptr().cast_mut();
            entry.CredentialBlobSize = size;
            entry.Persist = CRED_PERSIST_LOCAL_MACHINE;
            if CredWriteW(&entry, 0) == 0 {
                return Err(GetLastError());
            }
        }
        Ok(())
    }
}

#[cfg(not(windows))]
impl CredentialStore for SystemStore {
    fn read(&self, _: &str) -> std::result::Result<Option<Credential>, u32> {
        Ok(None)
    }
}

fn decode(blob: &[u8]) -> Option<String> {
    let (pairs, rest) = blob.as_chunks::<2>();
    let units: Vec<u16> = pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
    String::from_utf16(&units)
        .ok()
        .filter(|_| rest.is_empty())
        .or_else(|| String::from_utf8(blob.to_vec()).ok())
}

fn find(store: &dyn CredentialStore, name: &str) -> std::result::Result<Option<Credential>, u32> {
    match store.read(SERVICE)? {
        Some(entry) if entry.user_name == name => Ok(Some(entry)),
        _ => store.read(&format!("{name}@{SERVICE}")),
    }
}

pub fn save_key(
    store: &dyn CredentialStore,
    name: &str,
    key: &str,
) -> std::result::Result<(), u32> {
    let target = match store.read(SERVICE)? {
        Some(entry) if entry.user_name == name => SERVICE.to_owned(),
        _ => format!("{name}@{SERVICE}"),
    };
    let blob: Vec<u8> = key.encode_utf16().flat_map(u16::to_le_bytes).collect();
    store.write(&target, name, &blob)
}

pub fn vault_key(store: &dyn CredentialStore, name: &str) -> String {
    match find(store, name) {
        Ok(entry) => entry
            .and_then(|entry| decode(&entry.blob))
            .map_or_else(String::new, |key| key.trim().to_owned()),
        Err(code) => {
            log::warn!("credential manager: error {code}");
            String::new()
        }
    }
}
