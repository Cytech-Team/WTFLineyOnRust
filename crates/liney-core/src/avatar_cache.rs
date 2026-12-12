use std::hash::{Hash, Hasher};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::paths::AppPaths;

const MAX_AVATAR_BYTES: usize = 4 * 1024 * 1024;
const AVATAR_HOST: &str = "https://profile.line-scdn.net/";

fn cache_key(url: &str) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn looks_like_image(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x89, b'P', b'N', b'G']) || bytes.starts_with(&[0xFF, 0xD8, 0xFF])
}

/// Cache a profile image under the app's private cache directory. Only the
/// LINE profile CDN is accepted; redirects are followed but the final host is
/// not re-checked, so the body is size-limited and image-signature checked.
pub async fn cache(paths: &AppPaths, http: &reqwest::Client, url: &str) -> Result<PathBuf> {
    if !url.starts_with(AVATAR_HOST) {
        return Err(Error::Message("unsupported avatar host".into()));
    }
    let dir = paths.cache().join("avatars");
    let path = dir.join(format!("{}.img", cache_key(url)));
    if let Ok(metadata) = std::fs::metadata(&path)
        && metadata.len() > 100
    {
        return Ok(path);
    }
    let response = http
        .get(url)
        .send()
        .await
        .map_err(|error| Error::Message(format!("avatar request: {error}")))?;
    if !response.status().is_success() {
        return Err(Error::Message(format!(
            "avatar request returned {}",
            response.status()
        )));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|error| Error::Message(format!("avatar body: {error}")))?;
    if bytes.is_empty() || bytes.len() > MAX_AVATAR_BYTES || !looks_like_image(&bytes) {
        return Err(Error::Message(
            "avatar response is not a supported image".into(),
        ));
    }
    create_private_dir(&dir).await?;
    let temporary = path.with_extension("part");
    tokio::fs::write(&temporary, &bytes).await?;
    harden(&temporary)?;
    tokio::fs::rename(&temporary, &path).await?;
    Ok(path)
}

async fn create_private_dir(dir: &Path) -> Result<()> {
    tokio::fs::create_dir_all(dir).await?;
    tokio::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).await?;
    Ok(())
}

fn harden(path: &Path) -> Result<()> {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(())
}
