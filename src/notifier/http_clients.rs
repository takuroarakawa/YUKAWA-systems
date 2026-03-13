use async_trait::async_trait;
use reqwest::Client;
use serde::Serialize;

use crate::{
    error::{Result, WatchmanError},
    model::AlertEvent,
    notifier::{AlertNotifier, VoiceAlerter},
};

#[derive(Clone)]
pub struct HttpNotificationClient {
    client: Client,
    endpoint: String,
    api_key: Option<String>,
    customer_contact: String,
}

impl HttpNotificationClient {
    pub fn new(endpoint: String, api_key: Option<String>, customer_contact: String) -> Self {
        Self {
            client: Client::new(),
            endpoint,
            api_key,
            customer_contact,
        }
    }
}

#[derive(Serialize)]
struct NotificationPayload {
    to: String,
    rack_id: String,
    detected_at: String,
    color: String,
    mode: String,
    message: String,
    capture_path: Option<String>,
    reason: String,
}

#[async_trait]
impl AlertNotifier for HttpNotificationClient {
    async fn notify(&self, event: &AlertEvent) -> Result<()> {
        let payload = NotificationPayload {
            to: self.customer_contact.clone(),
            rack_id: event.rack_id.clone(),
            detected_at: event.detected_at.to_rfc3339(),
            color: format!("{:?}", event.state.color),
            mode: format!("{:?}", event.state.mode),
            message: format!(
                "[AADC Watchman] Rack {} anomaly at {}: {:?}/{:?}",
                event.rack_id,
                event.detected_at.to_rfc3339(),
                event.state.color,
                event.state.mode
            ),
            capture_path: event.capture_path.clone(),
            reason: event.reason.clone(),
        };

        let mut request = self.client.post(&self.endpoint).json(&payload);
        if let Some(api_key) = &self.api_key {
            request = request.bearer_auth(api_key);
        }

        let response = request.send().await?;
        if !response.status().is_success() {
            return Err(WatchmanError::Notification(format!(
                "notification endpoint returned status {}",
                response.status()
            )));
        }

        Ok(())
    }
}

#[derive(Clone)]
pub struct TwilioVoiceStubClient {
    client: Client,
    endpoint: String,
    auth_token: Option<String>,
    to: String,
    from: String,
}

impl TwilioVoiceStubClient {
    pub fn new(endpoint: String, auth_token: Option<String>, to: String, from: String) -> Self {
        Self {
            client: Client::new(),
            endpoint,
            auth_token,
            to,
            from,
        }
    }
}

#[derive(Serialize)]
struct VoicePayload {
    to: String,
    from: String,
    rack_id: String,
    detected_at: String,
    script: String,
}

#[async_trait]
impl VoiceAlerter for TwilioVoiceStubClient {
    async fn alert(&self, event: &AlertEvent) -> Result<()> {
        let payload = VoicePayload {
            to: self.to.clone(),
            from: self.from.clone(),
            rack_id: event.rack_id.clone(),
            detected_at: event.detected_at.to_rfc3339(),
            script: format!(
                "AADC alert. Rack {} changed to {:?}, mode {:?}, detected at {}.",
                event.rack_id,
                event.state.color,
                event.state.mode,
                event.detected_at.to_rfc3339()
            ),
        };

        let mut request = self.client.post(&self.endpoint).json(&payload);
        if let Some(auth_token) = &self.auth_token {
            request = request.bearer_auth(auth_token);
        }

        let response = request.send().await?;
        if !response.status().is_success() {
            return Err(WatchmanError::Notification(format!(
                "voice endpoint returned status {}",
                response.status()
            )));
        }

        Ok(())
    }
}
