//! 自律通知レイヤー
//! Twilio / SendGrid API を叩くための構造体とインターフェース
//! 異常検知時にメール・音声で顧客へ報告

use anyhow::Result;
use async_trait::async_trait;
use serde::Serialize;
use tracing::{info, warn};

use crate::models::AlertEvent;

/// 通知トレイト（将来的なWebSocket/Flutter連携を見据えた分離）
#[async_trait]
pub trait Notifier: Send + Sync {
    /// アラートを送信（メール/メッセージ）
    async fn send_alert(&self, event: &AlertEvent) -> Result<()>;

    /// 音声架電のトリガー（Twilio等）
    async fn trigger_voice_alert(&self, event: &AlertEvent) -> Result<()>;
}

/// SendGrid メール送信用の設定
#[derive(Debug, Clone)]
pub struct SendGridConfig {
    pub api_key: String,
    pub from_email: String,
    pub from_name: String,
}

/// Twilio 音声用の設定
#[derive(Debug, Clone)]
pub struct TwilioConfig {
    pub account_sid: String,
    pub auth_token: String,
    pub from_number: String,
}

/// 顧客の担当者情報
#[derive(Debug, Clone)]
pub struct ContactInfo {
    pub email: Option<String>,
    pub phone: Option<String>,
}

/// SendGrid API リクエスト用のボディ
#[derive(Debug, Serialize)]
struct SendGridEmailBody {
    personalizations: Vec<Personalization>,
    from: EmailAddress,
    subject: String,
    content: Vec<EmailContent>,
}

#[derive(Debug, Serialize)]
struct Personalization {
    to: Vec<EmailAddress>,
    #[serde(skip_serializing_if = "Option::is_none")]
    subject: Option<String>,
}

#[derive(Debug, Serialize)]
struct EmailAddress {
    email: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
}

#[derive(Debug, Serialize)]
struct EmailContent {
    r#type: String,
    value: String,
}

/// 通知サービス：メール + 音声の2系統を非同期で実行
pub struct NotificationService {
    sendgrid: Option<SendGridConfig>,
    twilio: Option<TwilioConfig>,
    default_contact: ContactInfo,
}

impl NotificationService {
    pub fn new(default_contact: ContactInfo) -> Self {
        Self {
            sendgrid: None,
            twilio: None,
            default_contact,
        }
    }

    pub fn with_sendgrid(mut self, config: SendGridConfig) -> Self {
        self.sendgrid = Some(config);
        self
    }

    pub fn with_twilio(mut self, config: TwilioConfig) -> Self {
        self.twilio = Some(config);
        self
    }

    /// アラートを2系統で非同期送信（メール・音声を並列実行）
    pub async fn notify(&self, event: &AlertEvent) -> Result<()> {
        let event = event.clone();

        let (r1, r2) = tokio::join!(
            async {
                if self.sendgrid.is_some() {
                    self.send_alert(&event).await
                } else {
                    info!("SendGrid not configured, skipping email notification");
                    Ok(())
                }
            },
            async {
                if self.twilio.is_some() {
                    self.trigger_voice_alert(&event).await
                } else {
                    info!("Twilio not configured, skipping voice alert");
                    Ok(())
                }
            }
        );

        if let Err(e) = r1 {
            warn!("Email notification failed: {}", e);
        }
        if let Err(e) = r2 {
            warn!("Voice alert failed: {}", e);
        }

        Ok(())
    }
}

#[async_trait]
impl Notifier for NotificationService {
    async fn send_alert(&self, event: &AlertEvent) -> Result<()> {
        let config = self
            .sendgrid
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("SendGrid not configured"))?;

        let to_email = self
            .default_contact
            .email
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("No recipient email configured"))?;

        let body = SendGridEmailBody {
            personalizations: vec![Personalization {
                to: vec![EmailAddress {
                    email: to_email.clone(),
                    name: None,
                }],
                subject: None,
            }],
            from: EmailAddress {
                email: config.from_email.clone(),
                name: Some(config.from_name.clone()),
            },
            subject: format!("[AADC] Alert: Rack {} - {}", event.rack_id, event.color.as_str()),
            content: vec![EmailContent {
                r#type: "text/plain".to_string(),
                value: event.notification_body(),
            }],
        };

        let client = reqwest::Client::new();
        let resp = client
            .post("https://api.sendgrid.com/v3/mail/send")
            .header("Authorization", format!("Bearer {}", config.api_key))
            .json(&body)
            .send()
            .await?;

        if !resp.status().is_success() {
            anyhow::bail!("SendGrid API error: {}", resp.text().await?);
        }

        info!("Email notification sent for rack {}", event.rack_id);
        Ok(())
    }

    async fn trigger_voice_alert(&self, event: &AlertEvent) -> Result<()> {
        let config = self
            .twilio
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Twilio not configured"))?;

        let to_phone = self
            .default_contact
            .phone
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("No recipient phone configured"))?;

        // Twilio TwiML でAI音声読み上げをトリガーするためのURL（Stub）
        // 実際には Twilio Function または外部TTS API のURLを指定
        let time_str = event.detected_at.format("%Y-%m-%d %H:%M UTC").to_string();
        let twiml_url = format!(
            "https://handler.twilio.com/twiml/ALERT_STUB?rack_id={}&color={}&time={}",
            urlencoding::encode(&event.rack_id),
            urlencoding::encode(event.color.as_str()),
            urlencoding::encode(&time_str)
        );

        let params = [
            ("To", to_phone.as_str()),
            ("From", &config.from_number),
            ("Url", &twiml_url),
        ];

        let client = reqwest::Client::new();
        let resp = client
            .post(format!(
                "https://api.twilio.com/2010-04-01/Accounts/{}/Calls.json",
                config.account_sid
            ))
            .basic_auth(&config.account_sid, Some(&config.auth_token))
            .form(&params)
            .send()
            .await?;

        if !resp.status().is_success() {
            anyhow::bail!("Twilio API error: {}", resp.text().await?);
        }

        info!("Voice alert triggered for rack {}", event.rack_id);
        Ok(())
    }
}
