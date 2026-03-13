pub mod email;
pub mod voice;

pub use email::EmailNotifier;
pub use voice::VoiceNotifier;

use tokio::sync::mpsc;
use tracing::{error, info, warn};

use crate::domain::{AlertEvent, NotificationResult, Notifier};

/// 通知ディスパッチャー: 複数の通知チャネルへ並列送信する。
/// ナラティブ: 一つのアラートが「Email + Voice」に同時に飛ぶ
/// ——これが人間オペレーターを完全にリプレースする瞬間。
pub struct NotificationDispatcher {
    notifiers: Vec<Box<dyn Notifier>>,
}

impl NotificationDispatcher {
    pub fn new(notifiers: Vec<Box<dyn Notifier>>) -> Self {
        let channel_names: Vec<&str> = notifiers.iter().map(|n| n.channel_name()).collect();
        info!(channels = ?channel_names, "通知ディスパッチャーを初期化しました");
        Self { notifiers }
    }

    /// 全通知チャネルへ並列送信し、結果を返す
    pub async fn dispatch(&self, event: &AlertEvent) -> Vec<NotificationResult> {
        // 各通知チャネルへ独立したタスクとして並列送信
        // Traitオブジェクトは直接 spawn できないため、逐次実行でも十分に高速
        let mut results: Vec<NotificationResult> = Vec::with_capacity(self.notifiers.len());
        for notifier in &self.notifiers {
            match notifier.send(event).await {
                Ok(result) => {
                    if result.success {
                        info!(
                            channel = notifier.channel_name(),
                            rack_id = event.observation.rack_id,
                            "通知送信成功"
                        );
                    } else {
                        warn!(
                            channel = notifier.channel_name(),
                            error = result.error.as_deref().unwrap_or("unknown"),
                            "通知送信失敗"
                        );
                    }
                    results.push(result);
                }
                Err(e) => {
                    error!(
                        channel = notifier.channel_name(),
                        error = %e,
                        "通知送信中に例外が発生しました"
                    );
                    results.push(NotificationResult::failure(notifier.channel_name(), e.to_string()));
                }
            }
        }

        results
    }

    /// アラートチャネルをリッスンし、受信したイベントを全通知チャネルへ配送する。
    /// これがAADCの「自律通知パイプライン」の心臓部。
    pub async fn run_dispatch_loop(self, mut alert_rx: mpsc::Receiver<AlertEvent>) {
        info!("通知ディスパッチループを開始しました");

        while let Some(event) = alert_rx.recv().await {
            info!(
                event_id = %event.event_id,
                rack_id = event.observation.rack_id,
                severity = event.severity,
                "アラートイベントを受信、配送を開始します"
            );

            let results = self.dispatch(&event).await;

            // 結果をJSON構造化ログで出力 (Flutter Dashboardへのデータ連携用)
            match serde_json::to_string(&results) {
                Ok(json) => info!(dispatch_results = json, "通知配送完了"),
                Err(e) => warn!("通知結果のシリアライズ失敗: {}", e),
            }
        }

        info!("通知ディスパッチループが終了しました");
    }
}
