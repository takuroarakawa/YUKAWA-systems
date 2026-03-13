/// Twilio Voice通知: 異常検知時にAI音声で顧客担当者へ自動架電する。
/// ナラティブ: 「緊急電話」として最高優先度の異常(Red)時に発動する。
/// これはAADCの「最後の防衛線」 — メールを見ていない担当者を叩き起こす。

use anyhow::Result;
use async_trait::async_trait;
use reqwest::Client;
use serde::Deserialize;
use tracing::{error, info};

use crate::domain::{AlertEvent, LedColor, NotificationResult, Notifier};

/// Twilio CallsエンドポイントのレスポンスBody
#[derive(Debug, Deserialize)]
struct TwilioCallResponse {
    sid: String,
    status: String,
}

/// TwiML (Twilio Markup Language) ビルダー
/// AI音声（Alice）で読み上げるスクリプトを生成する
struct TwimlBuilder;

impl TwimlBuilder {
    fn build_alert_script(event: &AlertEvent) -> String {
        let severity_phrase = match event.observation.color {
            LedColor::Red => "緊急アラートです。即時対応が必要です。",
            LedColor::Amber => "警告アラートです。状態を確認してください。",
            _ => "通知があります。",
        };

        // TwiMLのSayタグでAI音声合成を制御する
        // language="ja-JP" voice="Polly.Takumi" でAmazon Polly日本語音声を使用
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<Response>
  <Pause length="1"/>
  <Say language="ja-JP" voice="Polly.Takumi">
    こちらは、YUKAWA LLC の自律監視システム、AADCウォッチマンです。
    {severity_phrase}
    対象ラックID: {rack_id}。
    異常検知時刻: {time}。
    現在の状態: {color}。
    ダッシュボードにログインし、状況を確認してください。
    このメッセージを繰り返します。
  </Say>
  <Pause length="1"/>
  <Say language="ja-JP" voice="Polly.Takumi">
    対象ラックID: {rack_id}。
    現在の状態: {color}。
    以上です。
  </Say>
</Response>"#,
            severity_phrase = severity_phrase,
            rack_id = event.observation.rack_id,
            time = event.observation.observed_at.format("%Y年%m月%d日 %H時%M分"),
            color = event.observation.color.as_str(),
        )
    }
}

/// Twilio Programmable Voice クライアント
pub struct VoiceNotifier {
    client: Client,
    account_sid: String,
    auth_token: String,
    from_number: String,
    to_number: String,
    /// TwiMLを提供するPublic URL (TwilioがGETリクエストを送るWebhook)
    /// 本番環境ではAADCのWebサーバーがこのURLを提供する
    twiml_webhook_url: Option<String>,
    /// Redのみ架電する場合はtrue、全異常で架電する場合はfalse
    red_only: bool,
}

impl VoiceNotifier {
    pub fn new(
        account_sid: impl Into<String>,
        auth_token: impl Into<String>,
        from_number: impl Into<String>,
        to_number: impl Into<String>,
        twiml_webhook_url: Option<String>,
        red_only: bool,
    ) -> Result<Self> {
        let client = Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .build()?;

        Ok(Self {
            client,
            account_sid: account_sid.into(),
            auth_token: auth_token.into(),
            from_number: from_number.into(),
            to_number: to_number.into(),
            twiml_webhook_url,
            red_only,
        })
    }

    fn should_call(&self, event: &AlertEvent) -> bool {
        if self.red_only {
            event.observation.color == LedColor::Red
        } else {
            event.observation.color.is_anomalous()
        }
    }
}

#[async_trait]
impl Notifier for VoiceNotifier {
    fn channel_name(&self) -> &str {
        "voice/twilio"
    }

    async fn send(&self, event: &AlertEvent) -> Result<NotificationResult> {
        if !self.should_call(event) {
            return Ok(NotificationResult::success(
                "voice/twilio",
                "SKIPPED: severity threshold not met",
            ));
        }

        let url = format!(
            "https://api.twilio.com/2010-04-01/Accounts/{}/Calls.json",
            self.account_sid
        );

        // TwiMLのWebhook URLがあればそちらを使用、なければインラインTwiMLを使う
        let mut form_params = vec![
            ("To", self.to_number.clone()),
            ("From", self.from_number.clone()),
        ];

        if let Some(ref webhook_url) = self.twiml_webhook_url {
            form_params.push(("Url", webhook_url.clone()));
        } else {
            // インラインTwiML (テスト用途)
            let twiml = TwimlBuilder::build_alert_script(event);
            form_params.push(("Twiml", twiml));
        }

        let response = self
            .client
            .post(&url)
            .basic_auth(&self.account_sid, Some(&self.auth_token))
            .form(&form_params)
            .send()
            .await;

        match response {
            Ok(resp) if resp.status().is_success() => {
                let call: TwilioCallResponse = resp.json().await?;
                info!(
                    channel = "voice/twilio",
                    rack_id = event.observation.rack_id,
                    call_sid = call.sid,
                    call_status = call.status,
                    "音声通話を開始しました"
                );
                Ok(NotificationResult::success("voice/twilio", call.sid))
            }
            Ok(resp) => {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                let err_msg = format!("Twilio APIエラー: {} — {}", status, body);
                error!(channel = "voice/twilio", error = err_msg);
                Ok(NotificationResult::failure("voice/twilio", err_msg))
            }
            Err(e) => {
                let err_msg = format!("HTTP接続エラー: {}", e);
                error!(channel = "voice/twilio", error = err_msg);
                Ok(NotificationResult::failure("voice/twilio", err_msg))
            }
        }
    }
}
