use async_trait::async_trait;
use reqwest::Client;

use crate::{
    error::{Result, WatchmanError},
    model::{AlertEvent, DetectionLog, StreamEvent},
    sink::EventSink,
};

#[derive(Clone)]
pub struct HttpEventSink {
    client: Client,
    endpoint: String,
    api_key: Option<String>,
}

impl HttpEventSink {
    pub fn new(endpoint: String, api_key: Option<String>) -> Self {
        Self {
            client: Client::new(),
            endpoint,
            api_key,
        }
    }

    async fn publish(&self, event: StreamEvent) -> Result<()> {
        let mut request = self.client.post(&self.endpoint).json(&event);
        if let Some(api_key) = &self.api_key {
            request = request.bearer_auth(api_key);
        }

        let response = request.send().await?;
        if !response.status().is_success() {
            return Err(WatchmanError::Notification(format!(
                "event sink endpoint returned status {}",
                response.status()
            )));
        }
        Ok(())
    }
}

#[async_trait]
impl EventSink for HttpEventSink {
    async fn publish_detection(&self, log: &DetectionLog) -> Result<()> {
        self.publish(StreamEvent::Detection(log.clone())).await
    }

    async fn publish_alert(&self, event: &AlertEvent) -> Result<()> {
        self.publish(StreamEvent::Alert(event.clone())).await
    }
}
