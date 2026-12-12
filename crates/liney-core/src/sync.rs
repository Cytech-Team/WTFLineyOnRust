/// Sync policy for the Rust client:
/// - PUSH (LEGY) is the live transport.
/// - Polling is a fallback and stops when push is healthy.
/// - Startup refreshes the cached list first, then runs bounded delta sync.
/// - A full-account sync is an explicit maintenance action, never startup.
pub struct SyncPolicy {
    pub polling_interval_ms: u64,
    pub full_sync_on_startup: bool,
}

impl Default for SyncPolicy {
    fn default() -> Self {
        Self {
            polling_interval_ms: 30_000,
            full_sync_on_startup: false,
        }
    }
}
