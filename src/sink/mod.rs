pub mod http_sink;

use async_trait::async_trait;

use crate::{
    error::Result,
    model::{AlertEvent, DetectionLog, StreamEvent},
};

#[async_trait]
pub trait EventSink: Send + Sync {
    async fn publish_detection(&self, log: &DetectionLog) -> Result<()>;
    async fn publish_alert(&self, event: &AlertEvent) -> Result<()>;
}

pub struct NoopEventSink;

#[async_trait]
impl EventSink for NoopEventSink {
    async fn publish_detection(&self, _log: &DetectionLog) -> Result<()> {
        Ok(())
    }

    async fn publish_alert(&self, _event: &AlertEvent) -> Result<()> {
        Ok(())
    }
}

pub struct StructuredStdoutSink;

#[async_trait]
impl EventSink for StructuredStdoutSink {
    async fn publish_detection(&self, log: &DetectionLog) -> Result<()> {
        let envelope = StreamEvent::Detection(log.clone());
        println!("{}", serde_json::to_string(&envelope)?);
        Ok(())
    }

    async fn publish_alert(&self, event: &AlertEvent) -> Result<()> {
        let envelope = StreamEvent::Alert(event.clone());
        println!("{}", serde_json::to_string(&envelope)?);
        Ok(())
    }
}
