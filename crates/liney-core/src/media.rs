/// Media is cache-first and viewport-driven. The GTK list requests a thumbnail
/// when a row becomes visible; nothing warms a large batch on startup.
pub struct MediaManager;
