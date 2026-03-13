/// アラートエンジン: 観測データからアラートイベントを生成する。
/// ナラティブ: これは「編集者」の役割。
/// 「何が起きたか」ではなく「何が変わったか」「なぜ重要か」を判断する。

use std::collections::HashMap;
use tokio::sync::mpsc;
use tracing::{debug, info, warn};

use crate::domain::{AlertEvent, LedColor, LedObservation};

/// アラート判定の設定
#[derive(Debug, Clone)]
pub struct AlertConfig {
    /// 同一ラックで連続N回異常検知して初めてアラートを発火 (誤検知低減)
    pub consecutive_threshold: u32,
    /// キャプチャ画像の保存先ディレクトリ
    pub capture_output_dir: String,
}

impl Default for AlertConfig {
    fn default() -> Self {
        Self {
            consecutive_threshold: 2,
            capture_output_dir: "./captures".to_string(),
        }
    }
}

/// ラックごとのアラート状態を追跡する内部構造体
#[derive(Debug, Default)]
struct RackAlertState {
    last_color: Option<LedColor>,
    consecutive_anomaly_count: u32,
    total_alerts_fired: u64,
}

/// 観測データを受け取り、アラートイベントを発火するエンジン
pub struct AlertEngine {
    config: AlertConfig,
    /// ラックID -> アラート状態のマップ
    rack_states: HashMap<String, RackAlertState>,
    /// アラートイベントを下流(通知レイヤー)へ送るチャネル
    alert_tx: mpsc::Sender<AlertEvent>,
}

impl AlertEngine {
    pub fn new(config: AlertConfig, alert_tx: mpsc::Sender<AlertEvent>) -> Self {
        info!(
            consecutive_threshold = config.consecutive_threshold,
            capture_dir = config.capture_output_dir,
            "アラートエンジンを初期化しました"
        );
        Self {
            config,
            rack_states: HashMap::new(),
            alert_tx,
        }
    }

    /// 1フレーム分の観測結果を処理し、必要に応じてアラートを発火する。
    ///
    /// 判定ロジック:
    /// 1. 状態が Green -> 非Green に変化した場合 (状態遷移アラート)
    /// 2. 既に非Green で consecutive_threshold 回連続した場合 (持続異常アラート)
    pub async fn process_observations(&mut self, observations: &[LedObservation]) {
        for obs in observations {
            self.process_single_observation(obs).await;
        }
    }

    async fn process_single_observation(&mut self, obs: &LedObservation) {
        let state = self.rack_states.entry(obs.rack_id.clone()).or_default();
        let previous_color = state.last_color;

        // 状態遷移の検出
        let is_state_change = previous_color.map(|prev| prev != obs.color).unwrap_or(false);
        let is_anomalous = obs.color.is_anomalous();

        if is_anomalous {
            state.consecutive_anomaly_count += 1;
        } else {
            // 正常復帰: カウンターをリセット
            if state.consecutive_anomaly_count > 0 {
                info!(
                    rack_id = obs.rack_id,
                    previous_anomaly_count = state.consecutive_anomaly_count,
                    "ラックが正常状態に復帰しました"
                );
            }
            state.consecutive_anomaly_count = 0;
        }

        state.last_color = Some(obs.color);

        // アラート発火の判定
        let should_fire = is_anomalous && (
            // 条件A: 状態遷移 (GreenからAmber/Redへ)
            (is_state_change && previous_color == Some(LedColor::Green))
            // 条件B: 閾値を超えた連続異常
            || state.consecutive_anomaly_count >= self.config.consecutive_threshold
        );

        if should_fire {
            state.total_alerts_fired += 1;
            self.fire_alert(obs, previous_color).await;
        } else {
            debug!(
                rack_id = obs.rack_id,
                color = obs.color.as_str(),
                consecutive = state.consecutive_anomaly_count,
                "観測結果: アラート不要"
            );
        }
    }

    async fn fire_alert(&self, obs: &LedObservation, previous_color: Option<LedColor>) {
        let event = AlertEvent::new(obs.clone(), previous_color);

        warn!(
            event_id = %event.event_id,
            rack_id = obs.rack_id,
            color = obs.color.as_str(),
            severity = event.severity,
            "アラートイベントを発火しました"
        );

        // チャネルへ送信 (通知レイヤーが非同期で受信する)
        if let Err(e) = self.alert_tx.send(event).await {
            // チャネルが閉じていてもパニックしない (shutdown時の正常系)
            warn!("アラートチャネルへの送信に失敗しました: {}", e);
        }
    }

    /// 現在の全ラック状態のサマリーを返す (ダッシュボード向け)
    pub fn state_summary(&self) -> Vec<RackStateSummary> {
        self.rack_states
            .iter()
            .map(|(rack_id, state)| RackStateSummary {
                rack_id: rack_id.clone(),
                current_color: state.last_color,
                consecutive_anomaly_count: state.consecutive_anomaly_count,
                total_alerts_fired: state.total_alerts_fired,
            })
            .collect()
    }
}

/// ダッシュボード/ログ向けのラック状態サマリー
#[derive(Debug, serde::Serialize)]
pub struct RackStateSummary {
    pub rack_id: String,
    pub current_color: Option<LedColor>,
    pub consecutive_anomaly_count: u32,
    pub total_alerts_fired: u64,
}
