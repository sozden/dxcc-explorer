//! Keeps the Club Log API token in the operating system's credential store
//! (Windows Credential Manager, macOS Keychain, Secret Service on Linux), as
//! Club Log recommends, instead of the plain settings file. Where there is no
//! credential store (a Linux system without GNOME Keyring or KWallet) the token
//! goes to a file in the program's data folder that only the user can read.

const SERVICE: &str = "dxcc-explorer";
const ACCOUNT: &str = "clublog-api-token";

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
mod keystore {
    use super::{ACCOUNT, SERVICE};

    fn entry() -> Result<keyring::Entry, String> {
        keyring::Entry::new(SERVICE, ACCOUNT).map_err(|e| e.to_string())
    }

    pub fn load() -> Option<String> {
        entry().ok()?.get_password().ok()
    }

    pub fn save(token: &str) -> Result<(), String> {
        let e = entry()?;
        if token.is_empty() {
            match e.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                Err(x) => Err(x.to_string()),
            }
        } else {
            e.set_password(token).map_err(|x| x.to_string())
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod file {
    use super::{ACCOUNT, SERVICE};
    use std::path::PathBuf;

    fn path() -> Option<PathBuf> {
        eframe::storage_dir(SERVICE).map(|d| d.join(ACCOUNT))
    }

    pub fn load() -> Option<String> {
        std::fs::read_to_string(path()?).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    }

    pub fn save(token: &str) -> Result<(), String> {
        let p = path().ok_or("no data folder")?;
        if token.is_empty() {
            let _ = std::fs::remove_file(&p);
            return Ok(());
        }
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        std::fs::write(&p, token).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }
}

#[cfg(any(windows, target_os = "macos"))]
pub use keystore::{load, save};

/// Secret Service first; the private file when there is none.
#[cfg(target_os = "linux")]
pub fn load() -> Option<String> {
    keystore::load().or_else(file::load)
}

#[cfg(target_os = "linux")]
pub fn save(token: &str) -> Result<(), String> {
    match keystore::save(token) {
        Ok(()) => {
            let _ = file::save(""); // no copy left in a file
            Ok(())
        }
        Err(_) => file::save(token),
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub use file::{load, save};
