/// Offline-first send queue. A message is persisted before it reaches LINE,
/// shown immediately with a local id, and reconciled with the server id later.
pub struct Outbox;
