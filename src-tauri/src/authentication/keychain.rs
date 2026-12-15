use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde::de::DeserializeOwned;
use std::{fs::File, path::PathBuf, sync::Arc};

#[cfg(target_os = "macos")]
use security_framework::passwords::{PasswordOptions, generic_password, set_generic_password};

struct Entry {
    lock_path: Option<PathBuf>,
    #[cfg(target_os = "macos")]
    service: String,
    name: String,
}

pub(super) struct Store(Arc<Entry>);

pub(super) struct Keychain {
    _lock: Arc<File>,
    entry: Arc<Entry>,
}

#[cfg(target_os = "macos")]
pub(super) fn service(app_id: &str, key: &str) -> String {
    format!("{app_id}.{key}")
}

impl Store {
    pub(super) fn new(_app_id: &str, name: &str, directory: Option<PathBuf>) -> Self {
        let key = name.to_ascii_lowercase();
        Self(Arc::new(Entry {
            lock_path: directory.map(|mut dir| {
                let file = utf8_percent_encode(&key, NON_ALPHANUMERIC);
                dir.push(format!("{file}.lock"));
                dir
            }),
            #[cfg(target_os = "macos")]
            service: service(_app_id, &key),
            name: name.into(),
        }))
    }

    pub(super) async fn open<T>(&self) -> Result<(Keychain, T), String>
    where
        T: DeserializeOwned + Default + Send + 'static,
    {
        let entry = Arc::clone(&self.0);
        tokio::task::spawn_blocking(move || {
            let path = entry
                .lock_path
                .as_deref()
                .ok_or("No configuration directory is available.")?;
            let directory = path.parent().ok_or("No account directory is available.")?;
            let lock = std::fs::create_dir_all(directory)
                .and_then(|()| {
                    File::options()
                        .write(true)
                        .create(true)
                        .truncate(false)
                        .open(path)
                })
                .map_err(|_| format!("Could not open the {} account lock.", entry.name))?;
            lock.try_lock().map_err(|_| {
                format!(
                    "Another {} account operation is in progress. Try again.",
                    entry.name
                )
            })?;
            let store = Keychain {
                _lock: Arc::new(lock),
                entry,
            };
            let auth = match store.read()? {
                Some(data) => serde_json::from_slice(&data).map_err(|_| {
                    format!(
                        "The {} account data in Keychain is unreadable.",
                        store.entry.name
                    )
                })?,
                None => T::default(),
            };
            Ok((store, auth))
        })
        .await
        .map_err(|_| format!("Could not load {} accounts.", self.0.name))?
    }
}

impl Keychain {
    #[cfg(target_os = "macos")]
    fn read(&self) -> Result<Option<Vec<u8>>, String> {
        let query = PasswordOptions::new_generic_password(&self.entry.service, &self.entry.name);
        match generic_password(query) {
            Ok(data) => Ok(Some(data)),
            Err(err) if err.code() == security_framework_sys::base::errSecItemNotFound => Ok(None),
            Err(_) => Err(format!(
                "Allow Talksify to read {} accounts in Keychain and try again.",
                self.entry.name
            )),
        }
    }

    #[cfg(target_os = "macos")]
    pub(super) async fn save(&self, auth: &impl serde::Serialize) -> Result<(), String> {
        let data = serde_json::to_vec(auth)
            .map_err(|_| format!("Could not encode {} accounts.", self.entry.name))?;
        let entry = Arc::clone(&self.entry);
        let lock = Arc::clone(&self._lock);
        tokio::task::spawn_blocking(move || {
            let _lock = lock;
            set_generic_password(&entry.service, &entry.name, &data)
        })
        .await
        .map_err(|_| format!("Could not save {} accounts.", self.entry.name))?
        .map_err(|_| {
            format!(
                "Could not save {} accounts in Keychain. Allow access and try again.",
                self.entry.name
            )
        })
    }

    #[cfg(not(target_os = "macos"))]
    fn read(&self) -> Result<Option<Vec<u8>>, String> {
        Err(format!(
            "{} sign-in requires macOS Keychain.",
            self.entry.name
        ))
    }

    #[cfg(not(target_os = "macos"))]
    pub(super) async fn save(&self, _: &impl serde::Serialize) -> Result<(), String> {
        Err(format!(
            "{} sign-in requires macOS Keychain.",
            self.entry.name
        ))
    }
}

#[cfg(all(test, target_os = "macos"))]
pub(super) mod tests {
    pub(in crate::authentication) fn delete(app_id: &str, name: &str) {
        let service = super::service(app_id, &name.to_ascii_lowercase());
        if let Err(err) = security_framework::passwords::delete_generic_password(&service, name)
            && !std::thread::panicking()
        {
            assert_eq!(err.code(), security_framework_sys::base::errSecItemNotFound);
        }
    }
}
