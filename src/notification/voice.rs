use async_trait::async_trait;
use reqwest::Client;
use serde::Serialize;
use tracing::{error, info, instrument};

use crate::domain::alert::AlertEvent;
use crate::error::WatchmanError;

use super::traits::Notifier;

/// Twilio voice call notification channel.
/// Makes an automated phone call with TwiML-driven AI voice alert.
pub struct TwilioVoiceNotifier {
    client: Client,
    account_sid: String,
    auth_token: String,
    from_number: String,
    to_numbers: Vec<String>,
    twiml_base_url: String,
}

impl TwilioVoiceNotifier {
    pub fn new(
        account_sid: impl Into<String>,
        auth_token: impl Into<String>,
        from_number: impl Into<String>,
        to_numbers: Vec<String>,
        twiml_base_url: impl Into<String>,
    ) -> Self {
        Self {
            client: Client::new(),
            account_sid: account_sid.into(),
            auth_token: auth_token.into(),
            from_number: from_number.into(),
            to_numbers,
            twiml_base_url: twiml_base_url.into(),
        }
    }

    fn build_twiml_url(&self, event: &AlertEvent) -> String {
        format!(
            "{}/voice/alert?rack_id={}&severity={}&led_state={}&timestamp={}",
            self.twiml_base_url,
            urlencoding(event.rack_id.as_str()),
            urlencoding(&event.severity.to_string()),
            urlencoding(&event.current_state.to_string()),
            urlencoding(&event.timestamp.to_rfc3339()),
        )
    }

    async fn call_number(
        &self,
        to: &str,
        twiml_url: &str,
    ) -> Result<(), WatchmanError> {
        let url = format!(
            "https://api.twilio.com/2010-04-01/Accounts/{}/Calls.json",
            self.account_sid
        );

        let params = TwilioCallParams {
            to: to.to_string(),
            from: self.from_number.clone(),
            url: twiml_url.to_string(),
        };

        let response = self
            .client
            .post(&url)
            .basic_auth(&self.account_sid, Some(&self.auth_token))
            .form(&params)
            .send()
            .await
            .map_err(|e| WatchmanError::Notification(format!("Twilio request failed: {}", e)))?;

        let status = response.status();
        if status.is_success() {
            info!(to = %to, "Voice call initiated");
            Ok(())
        } else {
            let body = response.text().await.unwrap_or_default();
            error!(status = %status, body = %body, "Twilio API error");
            Err(WatchmanError::Notification(format!(
                "Twilio returned {}: {}",
                status, body
            )))
        }
    }
}

#[async_trait]
impl Notifier for TwilioVoiceNotifier {
    fn channel_name(&self) -> &str {
        "Twilio Voice"
    }

    #[instrument(skip(self, event), fields(channel = "voice", rack_id = %event.rack_id))]
    async fn notify(&self, event: &AlertEvent) -> Result<(), WatchmanError> {
        let twiml_url = self.build_twiml_url(event);

        let mut last_error = None;
        for number in &self.to_numbers {
            if let Err(e) = self.call_number(number, &twiml_url).await {
                error!(to = %number, error = %e, "Failed to call number");
                last_error = Some(e);
            }
        }

        if let Some(e) = last_error {
            if self.to_numbers.len() == 1 {
                return Err(e);
            }
        }

        Ok(())
    }
}

#[derive(Debug, Serialize)]
struct TwilioCallParams {
    #[serde(rename = "To")]
    to: String,
    #[serde(rename = "From")]
    from: String,
    #[serde(rename = "Url")]
    url: String,
}

/// Minimal percent-encoding for URL query parameters.
fn urlencoding(s: &str) -> String {
    s.replace('%', "%25")
        .replace(' ', "%20")
        .replace('+', "%2B")
        .replace('&', "%26")
        .replace('=', "%3D")
}
