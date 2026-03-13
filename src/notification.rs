use crate::config::{NotificationConfig, VoiceConfig};
use crate::error::AppResult;
use crate::types::{AlertEvent, DetectionSample};
use async_trait::async_trait;
use reqwest::Client;
use serde::Serialize;

#[async_trait]
pub trait NotificationSink: Send + Sync {
    async fn notify(&self, event: &AlertEvent) -> AppResult<()>;
}

#[async_trait]
pub trait VoiceAlertGateway: Send + Sync {
    async fn trigger_call(&self, event: &AlertEvent) -> AppResult<()>;
}

#[async_trait]
pub trait EventPublisher: Send + Sync {
    async fn publish_detection(&self, sample: &DetectionSample) -> AppResult<()>;
    async fn publish_alert(&self, event: &AlertEvent) -> AppResult<()>;
}

pub struct HttpNotificationClient {
    client: Client,
    config: NotificationConfig,
}

impl HttpNotificationClient {
    pub fn new(config: NotificationConfig) -> Self {
        Self {
            client: Client::new(),
            config,
        }
    }
}

#[async_trait]
impl NotificationSink for HttpNotificationClient {
    async fn notify(&self, event: &AlertEvent) -> AppResult<()> {
        #[derive(Serialize)]
        struct Payload<'a> {
            recipients: &'a [String],
            rack_id: &'a str,
            detected_at: String,
            current_color: &'a crate::types::LedColor,
            previous_color: &'a Option<crate::types::LedColor>,
            severity: &'a crate::types::AlertSeverity,
            message: &'a str,
            capture_path: &'a Option<std::path::PathBuf>,
        }

        let payload = Payload {
            recipients: &self.config.recipients,
            rack_id: &event.rack_id,
            detected_at: event.detected_at.to_rfc3339(),
            current_color: &event.current_color,
            previous_color: &event.previous_color,
            severity: &event.severity,
            message: &event.message,
            capture_path: &event.capture_path,
        };

        if self.config.endpoint.starts_with("stub://") {
            println!("{}", serde_json::to_string(&payload)?);
            return Ok(());
        }

        self.client
            .post(&self.config.endpoint)
            .json(&payload)
            .send()
            .await?
            .error_for_status()?;
        Ok(())
    }
}

pub struct TwilioVoiceStub {
    client: Client,
    config: VoiceConfig,
}

impl TwilioVoiceStub {
    pub fn new(config: VoiceConfig) -> Self {
        Self {
            client: Client::new(),
            config,
        }
    }
}

#[async_trait]
impl VoiceAlertGateway for TwilioVoiceStub {
    async fn trigger_call(&self, event: &AlertEvent) -> AppResult<()> {
        #[derive(Serialize)]
        struct Payload<'a> {
            to: &'a str,
            from: &'a str,
            rack_id: &'a str,
            detected_at: String,
            current_color: &'a crate::types::LedColor,
            script: String,
        }

        let payload = Payload {
            to: &self.config.to_number,
            from: &self.config.from_number,
            rack_id: &event.rack_id,
            detected_at: event.detected_at.to_rfc3339(),
            current_color: &event.current_color,
            script: format!(
                "Autonomous AI Data Center alert. Rack {} is now {} at {}.",
                event.rack_id,
                event.current_color.label(),
                event.detected_at.to_rfc3339()
            ),
        };

        if self.config.endpoint.starts_with("stub://") {
            println!("{}", serde_json::to_string(&payload)?);
            return Ok(());
        }

        self.client
            .post(&self.config.endpoint)
            .json(&payload)
            .send()
            .await?
            .error_for_status()?;
        Ok(())
    }
}

pub struct JsonStdoutPublisher;

#[async_trait]
impl EventPublisher for JsonStdoutPublisher {
    async fn publish_detection(&self, sample: &DetectionSample) -> AppResult<()> {
        println!("{}", serde_json::to_string(sample)?);
        Ok(())
    }

    async fn publish_alert(&self, event: &AlertEvent) -> AppResult<()> {
        println!("{}", serde_json::to_string(event)?);
        Ok(())
    }
}
