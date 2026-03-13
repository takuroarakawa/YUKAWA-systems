/// SendGridメール通知: 異常検知時に顧客担当者へメールを送信する。
/// ナラティブ: 「活字による記録」として証跡とビジネス通知を担う。

use anyhow::Result;
use async_trait::async_trait;
use reqwest::Client;
use serde::Serialize;
use tracing::{error, info};

use crate::domain::{AlertEvent, NotificationResult, Notifier};

/// SendGrid v3 API用のリクエスト構造体
#[derive(Debug, Serialize)]
struct SendGridRequest {
    personalizations: Vec<Personalization>,
    from: EmailAddress,
    subject: String,
    content: Vec<Content>,
}

#[derive(Debug, Serialize)]
struct Personalization {
    to: Vec<EmailAddress>,
}

#[derive(Debug, Serialize, Clone)]
struct EmailAddress {
    email: String,
    name: Option<String>,
}

#[derive(Debug, Serialize)]
struct Content {
    #[serde(rename = "type")]
    content_type: String,
    value: String,
}

/// SendGridを使ったメール通知クライアント
pub struct EmailNotifier {
    client: Client,
    api_key: String,
    from_email: String,
    from_name: String,
    to_email: String,
    to_name: Option<String>,
}

impl EmailNotifier {
    pub fn new(
        api_key: impl Into<String>,
        from_email: impl Into<String>,
        from_name: impl Into<String>,
        to_email: impl Into<String>,
        to_name: Option<String>,
    ) -> Result<Self> {
        let client = Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()?;

        Ok(Self {
            client,
            api_key: api_key.into(),
            from_email: from_email.into(),
            from_name: from_name.into(),
            to_email: to_email.into(),
            to_name,
        })
    }

    fn build_html_body(event: &AlertEvent) -> String {
        let color_hex = match event.observation.color {
            crate::domain::LedColor::Red => "#dc2626",
            crate::domain::LedColor::Amber => "#d97706",
            crate::domain::LedColor::Green => "#16a34a",
            crate::domain::LedColor::Unknown => "#6b7280",
        };

        format!(
            r#"<!DOCTYPE html>
<html lang="ja">
<head><meta charset="UTF-8"></head>
<body style="font-family: 'Helvetica Neue', Arial, sans-serif; max-width: 600px; margin: 0 auto; padding: 20px;">
  <div style="background: #0f172a; color: #f8fafc; padding: 24px; border-radius: 8px;">
    <h1 style="margin: 0 0 8px; font-size: 20px; color: #f8fafc;">
      ⚠️ AADC Watchman — サーバー異常検知
    </h1>
    <div style="background: #1e293b; border-left: 4px solid {color}; padding: 16px; border-radius: 4px; margin: 16px 0;">
      <p style="margin: 0 0 8px; color: #94a3b8; font-size: 13px;">現在の状態</p>
      <p style="margin: 0; font-size: 24px; font-weight: bold; color: {color};">{status}</p>
    </div>
    <table style="width: 100%; border-collapse: collapse; font-size: 14px;">
      <tr style="border-bottom: 1px solid #334155;">
        <td style="padding: 10px 0; color: #94a3b8; width: 40%;">ラックID</td>
        <td style="padding: 10px 0; color: #f1f5f9; font-family: monospace;">{rack_id}</td>
      </tr>
      <tr style="border-bottom: 1px solid #334155;">
        <td style="padding: 10px 0; color: #94a3b8;">検知時刻</td>
        <td style="padding: 10px 0; color: #f1f5f9;">{time} UTC</td>
      </tr>
      <tr style="border-bottom: 1px solid #334155;">
        <td style="padding: 10px 0; color: #94a3b8;">優先度</td>
        <td style="padding: 10px 0; color: #f1f5f9;">{severity} / 100</td>
      </tr>
      <tr>
        <td style="padding: 10px 0; color: #94a3b8;">イベントID</td>
        <td style="padding: 10px 0; color: #f1f5f9; font-family: monospace; font-size: 12px;">{event_id}</td>
      </tr>
    </table>
    <p style="color: #64748b; font-size: 12px; margin-top: 24px;">
      このメールはAADC Watchman自律監視システムにより自動送信されました。<br>
      YUKAWA LLC — Autonomous AI Data Center
    </p>
  </div>
</body>
</html>"#,
            color = color_hex,
            status = event.observation.color,
            rack_id = event.observation.rack_id,
            time = event.observation.observed_at.format("%Y-%m-%d %H:%M:%S"),
            severity = event.severity,
            event_id = event.event_id,
        )
    }
}

#[async_trait]
impl Notifier for EmailNotifier {
    fn channel_name(&self) -> &str {
        "email/sendgrid"
    }

    async fn send(&self, event: &AlertEvent) -> Result<NotificationResult> {
        let subject = format!(
            "[AADC Alert] {} — {} 異常検知",
            event.observation.rack_id,
            event.observation.color.as_str()
        );

        let payload = SendGridRequest {
            personalizations: vec![Personalization {
                to: vec![EmailAddress {
                    email: self.to_email.clone(),
                    name: self.to_name.clone(),
                }],
            }],
            from: EmailAddress {
                email: self.from_email.clone(),
                name: Some(self.from_name.clone()),
            },
            subject,
            content: vec![
                Content {
                    content_type: "text/plain".to_string(),
                    value: event.format_message(),
                },
                Content {
                    content_type: "text/html".to_string(),
                    value: Self::build_html_body(event),
                },
            ],
        };

        let response = self
            .client
            .post("https://api.sendgrid.com/v3/mail/send")
            .bearer_auth(&self.api_key)
            .json(&payload)
            .send()
            .await;

        match response {
            Ok(resp) if resp.status().is_success() => {
                let message_id = resp
                    .headers()
                    .get("x-message-id")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("unknown")
                    .to_string();

                info!(
                    channel = "email/sendgrid",
                    rack_id = event.observation.rack_id,
                    message_id = message_id,
                    "メール通知を送信しました"
                );
                Ok(NotificationResult::success("email/sendgrid", message_id))
            }
            Ok(resp) => {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                let err_msg = format!("SendGrid APIエラー: {} — {}", status, body);
                error!(channel = "email/sendgrid", error = err_msg);
                Ok(NotificationResult::failure("email/sendgrid", err_msg))
            }
            Err(e) => {
                let err_msg = format!("HTTP接続エラー: {}", e);
                error!(channel = "email/sendgrid", error = err_msg);
                Ok(NotificationResult::failure("email/sendgrid", err_msg))
            }
        }
    }
}
