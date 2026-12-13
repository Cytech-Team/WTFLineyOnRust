use std::hash::{Hash, Hasher};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::paths::AppPaths;

const MAX_MEDIA_BYTES: usize = 12 * 1024 * 1024;

/// LINE media CDNs this client will fetch. Anything else is rejected before a
/// request is made, so a poisoned message cannot make the client fetch an
/// arbitrary URL.
const MEDIA_HOSTS: &[&str] = &[
    "https://stickershop.line-scdn.net/",
    "https://profile.line-scdn.net/",
    "https://obs.line-scdn.net/",
    "https://obs-sg.line-apps.com/",
    "https://obs.line-apps.com/",
    "https://obs-th.line-apps.com/",
];

fn supported(url: &str) -> bool {
    url.starts_with("https://") && MEDIA_HOSTS.iter().any(|host| url.starts_with(host))
}

fn cache_key(url: &str) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn looks_like_image(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x89, b'P', b'N', b'G'])
        || bytes.starts_with(&[0xFF, 0xD8, 0xFF])
        || bytes.starts_with(b"GIF8")
        || (bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
}

pub fn cached(paths: &AppPaths, url: &str) -> Option<PathBuf> {
    if !supported(url) {
        return None;
    }
    let path = paths
        .cache()
        .join("media")
        .join(format!("{}.img", cache_key(url)));
    match std::fs::metadata(&path) {
        Ok(metadata) if metadata.len() > 100 => Some(path),
        _ => None,
    }
}

/// Cache a LINE image or sticker under the private cache directory. The host
/// is allowlisted, the body is size-limited and its image signature checked.
pub async fn cache(paths: &AppPaths, http: &reqwest::Client, url: &str) -> Result<PathBuf> {
    if !supported(url) {
        return Err(Error::Message("unsupported media host".into()));
    }
    if let Some(path) = cached(paths, url) {
        return Ok(path);
    }
    let response = http
        .get(url)
        .send()
        .await
        .map_err(|error| Error::Message(format!("media request: {error}")))?;
    if !response.status().is_success() {
        return Err(Error::Message(format!(
            "media request returned {}",
            response.status()
        )));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|error| Error::Message(format!("media body: {error}")))?;
    if bytes.is_empty() || bytes.len() > MAX_MEDIA_BYTES || !looks_like_image(&bytes) {
        return Err(Error::Message(
            "media response is not a supported image".into(),
        ));
    }
    let dir = paths.cache().join("media");
    create_private_dir(&dir).await?;
    let path = dir.join(format!("{}.img", cache_key(url)));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_line_cdns_are_supported() {
        assert!(supported(
            "https://stickershop.line-scdn.net/stickershop/v1/sticker/1/android/sticker.png"
        ));
        assert!(supported("https://obs.line-scdn.net/abc"));
        assert!(!supported("https://example.com/abc"));
        assert!(!supported("http://obs.line-scdn.net/abc"));
    }

    #[test]
    fn cache_keys_are_stable_and_url_specific() {
        let a = cache_key("https://obs.line-scdn.net/a");
        let b = cache_key("https://obs.line-scdn.net/a");
        let c = cache_key("https://obs.line-scdn.net/b");
        assert_eq!(a, b);
        assert_ne!(a, c);
    }
}
