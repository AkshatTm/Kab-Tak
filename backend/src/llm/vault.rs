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
