use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use line_rs::Device;
use line_rs::client::{Client, InitOptions, create_base_client};
use line_rs::storage::FileStorage;

use crate::error::Result;
use crate::paths::AppPaths;

/// LINE device identity. Keep the desktop class so behavior matches the
/// official desktop client family used by the Electron build.
pub fn default_device() -> Device {
    Device::DesktopWin
}

/// line-rs keeps the session as JSON in the same shape as LINEJS. The file is
/// private to this app (0700 directory, 0600 file) and never shared with the
/// Electron Liney data directory.
pub fn session_path(paths: &AppPaths) -> PathBuf {
    paths.session_file()
}

fn access_token_path(paths: &AppPaths) -> PathBuf {
    paths.data().join("access-token")
}

fn harden(path: &Path) -> Result<()> {
    if path.exists() {
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

fn init_options(paths: &AppPaths) -> Result<InitOptions> {
    let storage = FileStorage::new(session_path(paths))?;
    harden(&session_path(paths))?;
    Ok(InitOptions::new(default_device())
        .device_name("WTF Liney on Linux")
        .storage(storage))
}

fn load_access_token(paths: &AppPaths) -> Result<Option<String>> {
    let path = access_token_path(paths);
    if !path.exists() {
        return Ok(None);
    }
    let token = fs::read_to_string(&path)?;
    let token = token.trim();
    if token.is_empty() {
        return Ok(None);
    }
    Ok(Some(token.to_string()))
}

fn save_access_token(paths: &AppPaths, token: &str) -> Result<()> {
    let path = access_token_path(paths);
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&path)?;
    file.write_all(token.as_bytes())?;
    file.sync_all()?;
    harden(&path)
}

/// Restore a saved session. Returns None when this installation has never
/// logged in; returns an error when credentials exist but cannot be used.
pub async fn restore(paths: &AppPaths) -> Result<Option<Client>> {
    let token = load_access_token(paths)?;
    let storage_exists = session_path(paths).exists();
    if token.is_none() && !storage_exists {
        return Ok(None);
    }

    let base = create_base_client(init_options(paths)?)?;
    if let Some(token) = &token {
        base.set_auth_token(Some(token.clone()));
    }

    let mut ready = false;
    if base.auth_token().is_some() {
        match base.ready().await {
            Ok(()) => ready = true,
            Err(error) => {
                tracing::info!(%error, "stored access token was not accepted; trying refresh");
            }
        }
    }
    if !ready {
        base.try_refresh_token().await?;
        base.ready().await?;
    }
    if let Some(token) = base.auth_token() {
        save_access_token(paths, &token)?;
    }
    Ok(Some(Client::new(base)))
}

/// Log in with a QR code. on_qr_url receives the URL to render as a QR code;
/// on_pin receives the PIN to enter on the phone.
pub async fn login_with_qr(
    paths: &AppPaths,
    on_qr_url: impl Fn(String) + Send + Sync + 'static,
    on_pin: impl Fn(String) + Send + Sync + 'static,
) -> Result<Client> {
    let client = line_rs::client::login_with_qr(init_options(paths)?, on_qr_url, on_pin).await?;
    if let Some(token) = client.auth_token() {
        save_access_token(paths, &token)?;
    }
    Ok(client)
}

/// Log in with a LINE email (or phone number) and password. Some accounts
/// are asked to confirm a PIN on the phone; on_pin receives that code.
pub async fn login_with_password(
    paths: &AppPaths,
    email: &str,
    password: &str,
    on_pin: impl Fn(String) + Send + Sync + 'static,
) -> Result<Client> {
    let client =
        line_rs::client::login_with_password(init_options(paths)?, email, password, None, on_pin)
            .await?;
    if let Some(token) = client.auth_token() {
        save_access_token(paths, &token)?;
    }
    Ok(client)
}

/// Remove the saved credentials. Cached chats and messages are kept.
pub fn clear(paths: &AppPaths) -> Result<()> {
    for path in [access_token_path(paths), session_path(paths)] {
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::AppPaths;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_paths() -> AppPaths {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("wtf-liney-session-{stamp}"));
        AppPaths::new(root.join("data"), root.join("config"), root.join("cache"))
    }

    #[test]
    fn session_file_is_inside_the_private_data_dir() {
        let paths = temp_paths();
        assert!(session_path(&paths).starts_with(paths.data()));
        assert!(session_path(&paths).ends_with("line-rs-storage.json"));
    }

    #[test]
    fn access_token_roundtrip_is_private() {
        let paths = temp_paths();
        paths.ensure().expect("paths");
        save_access_token(&paths, "secret-token").expect("save token");
        assert_eq!(
            load_access_token(&paths).expect("load token").as_deref(),
            Some("secret-token")
        );
        let mode = fs::metadata(access_token_path(&paths))
            .expect("metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);

        clear(&paths).expect("clear");
        assert_eq!(load_access_token(&paths).expect("load token"), None);
    }

    #[tokio::test]
    async fn restore_without_credentials_is_none() {
        let paths = temp_paths();
        paths.ensure().expect("paths");
        assert!(restore(&paths).await.expect("restore").is_none());
    }
}
