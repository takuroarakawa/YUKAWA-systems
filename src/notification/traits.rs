use async_trait::async_trait;

use crate::domain::alert::AlertEvent;
use crate::error::WatchmanError;

/// Trait for all notification channels.
/// Each implementation handles one delivery method (email, voice, WebSocket, etc.).
#[async_trait]
pub trait Notifier: Send + Sync {
    /// Human-readable name for this notification channel.
    fn channel_name(&self) -> &str;

    /// Send an alert through this channel.
    async fn notify(&self, event: &AlertEvent) -> Result<(), WatchmanError>;
}
