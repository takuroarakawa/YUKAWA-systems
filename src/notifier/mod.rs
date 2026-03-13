pub mod http_clients;

use async_trait::async_trait;

use crate::{error::Result, model::AlertEvent};

#[async_trait]
pub trait AlertNotifier: Send + Sync {
    async fn notify(&self, event: &AlertEvent) -> Result<()>;
}

#[async_trait]
pub trait VoiceAlerter: Send + Sync {
    async fn alert(&self, event: &AlertEvent) -> Result<()>;
}

pub struct NoopNotifier;

#[async_trait]
impl AlertNotifier for NoopNotifier {
    async fn notify(&self, _event: &AlertEvent) -> Result<()> {
        Ok(())
    }
}

pub struct NoopVoiceAlerter;

#[async_trait]
impl VoiceAlerter for NoopVoiceAlerter {
    async fn alert(&self, _event: &AlertEvent) -> Result<()> {
        Ok(())
    }
}
