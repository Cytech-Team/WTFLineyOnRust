use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::error::Result;

/// All persistent state for this app lives under its own XDG directories.
/// It must never share a directory, session file, or single-instance lock with
/// the Electron Liney build.
#[derive(Debug, Clone)]
pub struct AppPaths {
    data: PathBuf,
    config: PathBuf,
    cache: PathBuf,
}

impl AppPaths {
    /// Explicit roots, used by tests and embedders.
    pub fn new(data: PathBuf, config: PathBuf, cache: PathBuf) -> Self {
        Self {
            data,
            config,
            cache,
        }
    }

    pub fn discover() -> Result<Self> {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        let data_home = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".local/share"));
        let config_home = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"));
        let cache_home = std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".cache"));
        Ok(Self {
            data: data_home.join("wtf-liney"),
            config: config_home.join("wtf-liney"),
            cache: cache_home.join("wtf-liney"),
        })
    }

    pub fn data(&self) -> &Path {
        &self.data
    }
    pub fn config(&self) -> &Path {
        &self.config
    }
    pub fn cache(&self) -> &Path {
        &self.cache
    }

    pub fn database_file(&self) -> PathBuf {
        self.data.join("liney.sqlite3")
    }
    pub fn session_file(&self) -> PathBuf {
        self.data.join("line-rs-storage.json")
    }
    pub fn settings_file(&self) -> PathBuf {
        self.config.join("settings.json")
    }

    /// Create the private directories with 0700 semantics.
    pub fn ensure(&self) -> Result<()> {
        for path in [&self.data, &self.config, &self.cache] {
            fs::create_dir_all(path)?;
            fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
        }
        Ok(())
    }
}
