use std::path::PathBuf;

use line_rs::Device;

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

/// Placeholder for the QR login entry point. The GTK login page will call this
/// through the core actor; it is intentionally not implemented in the scaffold.
pub async fn login_with_qr(_paths: &AppPaths) -> Result<()> {
    Err(crate::Error::Message("QR login is not wired yet".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::AppPaths;

    #[test]
    fn session_file_is_inside_the_private_data_dir() {
        let paths = AppPaths::discover().unwrap();
        assert!(session_path(&paths).starts_with(paths.data()));
        assert!(session_path(&paths).ends_with("line-rs-storage.json"));
    }
}
