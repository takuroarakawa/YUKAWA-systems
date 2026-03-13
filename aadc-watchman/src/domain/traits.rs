/// AADCの拡張インターフェース定義
/// ナラティブ: 「契約」としてのTrait。
/// 検知ロジックと通知ロジックを完全に分離し、
/// 将来的なOpenCV/ML/WebSocket実装の差し替えを可能にする。

use anyhow::Result;
use async_trait::async_trait;

use super::types::{AlertEvent, LedObservation, NotificationResult, RackConfig};

// -----------------------------------------------------------------------------
// 検知レイヤーのインターフェース
// -----------------------------------------------------------------------------

/// LED状態の検知器トレイト。
/// OpenCV実装・シミュレーター実装・テストモックが全てこれを満たす。
#[async_trait]
pub trait LedDetector: Send + Sync {
    /// 単一フレームを解析し、全ラックの観測結果を返す。
    async fn detect_frame(&mut self, racks: &[RackConfig]) -> Result<Vec<LedObservation>>;

    /// 異常フレームをキャプチャ画像として保存し、パスを返す。
    async fn capture_anomaly(&self, observation: &LedObservation, output_dir: &str) -> Result<String>;
}

// -----------------------------------------------------------------------------
// 通知レイヤーのインターフェース
// -----------------------------------------------------------------------------

/// 通知チャネルのトレイト。
/// Email, Voice, WebSocket, Slackなど各実装がこれを満たす。
#[async_trait]
pub trait Notifier: Send + Sync {
    /// チャネルの識別名
    fn channel_name(&self) -> &str;

    /// アラートイベントを送信する
    async fn send(&self, event: &AlertEvent) -> Result<NotificationResult>;
}

// -----------------------------------------------------------------------------
// WebSocket配信インターフェース (Flutter Dashboard向け)
// -----------------------------------------------------------------------------

/// ダッシュボードへリアルタイムデータをブロードキャストするトレイト。
/// 将来のFlutter統合時に具体実装を挿し込む。
#[allow(dead_code)]
#[async_trait]
pub trait DashboardBroadcaster: Send + Sync {
    /// 観測結果をダッシュボードへストリーミング
    async fn broadcast_observation(&self, obs: &LedObservation) -> Result<()>;

    /// アラートをダッシュボードへプッシュ
    async fn broadcast_alert(&self, event: &AlertEvent) -> Result<()>;
}
