use async_trait::async_trait;
use reqwest::Client;
use serde::Serialize;
use tracing::{error, info, instrument};

use crate::domain::alert::AlertEvent;
use crate::error::WatchmanError;

use super::traits::Notifier;

/// SendGrid email notification channel.
pub struct SendGridNotifier {
    client: Client,
    api_key: String,
    from_email: String,
    to_emails: Vec<String>,
}

impl SendGridNotifier {
    pub fn new(
        api_key: impl Into<String>,
        from_email: impl Into<String>,
        to_emails: Vec<String>,
    ) -> Self {
        Self {
            client: Client::new(),
            api_key: api_key.into(),
            from_email: from_email.into(),
            to_emails,
        }
    }

    fn build_payload(&self, event: &AlertEvent) -> SendGridPayload {
        let subject = format!(
            "[AADC {}] Rack {} – {} Alert",
            event.severity, event.rack_id, event.current_state.color
        );

        let body = format!(
            "AADC Watchman Alert\n\
             ─────────────────────────────\n\
             Alert ID:    {}\n\
             Rack ID:     {}\n\
             LED Point:   {}\n\
             Severity:    {}\n\
             LED State:   {}\n\
             Detected At: {}\n\
             ─────────────────────────────\n\
             {}\n\
             \n\
             This is an automated alert from the AADC Watchman system.\n\
             No human operator action is required unless physical repair is needed.",
            event.id,
            event.rack_id,
            event.roi_label,
            event.severity,
            event.current_state,
            event.timestamp.format("%Y-%m-%d %H:%M:%S UTC"),
            if let Some(ref path) = event.capture_path {
                format!("Capture saved: {}", path)
            } else {
                "No capture available.".to_string()
            },
        );

        let personalizations = self
            .to_emails
            .iter()
            .map(|email| Personalization {
                to: vec![EmailAddress {
                    email: email.clone(),
                }],
            })
            .collect();

        SendGridPayload {
            personalizations,
            from: EmailAddress {
                email: self.from_email.clone(),
            },
            subject,
            content: vec![Content {
                content_type: "text/plain".to_string(),
                value: body,
            }],
        }
    }
}

#[async_trait]
impl Notifier for SendGridNotifier {
    fn channel_name(&self) -> &str {
        "SendGrid Email"
    }

    #[instrument(skip(self, event), fields(channel = "email", rack_id = %event.rack_id))]
    async fn notify(&self, event: &AlertEvent) -> Result<(), WatchmanError> {
        let payload = self.build_payload(event);

        let response = self
            .client
            .post("https://api.sendgrid.com/v3/mail/send")
            .bearer_auth(&self.api_key)
            .json(&payload)
            .send()
            .await
            .map_err(|e| WatchmanError::Notification(format!("SendGrid request failed: {}", e)))?;

        let status = response.status();
        if status.is_success() {
            info!(
                rack_id = %event.rack_id,
                recipients = ?self.to_emails,
                "Email notification sent"
            );
            Ok(())
        } else {
            let body = response.text().await.unwrap_or_default();
            error!(status = %status, body = %body, "SendGrid API error");
            Err(WatchmanError::Notification(format!(
                "SendGrid returned {}: {}",
                status, body
            )))
        }
    }
}

#[derive(Debug, Serialize)]
struct SendGridPayload {
    personalizations: Vec<Personalization>,
    from: EmailAddress,
    subject: String,
    content: Vec<Content>,
}

#[derive(Debug, Serialize)]
struct Personalization {
    to: Vec<EmailAddress>,
}

#[derive(Debug, Serialize)]
struct EmailAddress {
    email: String,
}

#[derive(Debug, Serialize)]
struct Content {
    #[serde(rename = "type")]
    content_type: String,
    value: String,
}
