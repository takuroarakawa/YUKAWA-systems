//! アラートインテリジェンス
//! 状態変化検知・閾値判定・キャプチャ画像保存

use std::path::Path;
use tracing::info;

use crate::models::{AlertEvent, DetectionResult, LedColor};

/// アラート発火の閾値
#[derive(Debug, Clone)]
pub struct AlertThresholds {
    /// 信頼度の最小値（これ以下は無視）
    pub min_confidence: f64,
}

impl Default for AlertThresholds {
    fn default() -> Self {
        Self {
            min_confidence: 0.1,
        }
    }
}

/// アラートエンジン：検知結果を評価し、異常時にAlertEventを発火
pub struct AlertEngine {
    thresholds: AlertThresholds,
    snapshot_dir: Option<std::path::PathBuf>,
}

impl AlertEngine {
    pub fn new(snapshot_dir: Option<impl AsRef<Path>>) -> Self {
        let dir = snapshot_dir.map(|p| p.as_ref().to_path_buf());
        if let Some(ref d) = dir {
            let _ = std::fs::create_dir_all(d);
        }
        Self {
            thresholds: AlertThresholds::default(),
            snapshot_dir: dir,
        }
    }

    /// 閾値をカスタマイズ
    pub fn with_thresholds(mut self, thresholds: AlertThresholds) -> Self {
        self.thresholds = thresholds;
        self
    }

    /// 検知結果を評価し、アラートが必要ならSome(AlertEvent)を返す
    pub fn evaluate(
        &self,
        rack_id: &str,
        result: &DetectionResult,
        previous_color: Option<LedColor>,
    ) -> Option<AlertEvent> {
        if result.confidence < self.thresholds.min_confidence {
            return None;
        }

        if !result.color.requires_alert() {
            return None;
        }

        let _message = format!(
            "Rack {}: LED status {} at {}",
            rack_id,
            result.color.as_str(),
            chrono::Utc::now().format("%Y-%m-%d %H:%M:%S UTC")
        );

        let snapshot_path = self
            .snapshot_dir
            .as_ref()
            .and_then(|dir| {
                if let Err(e) = std::fs::create_dir_all(dir) {
                    tracing::warn!(dir = ?dir, error = %e, "Failed to create snapshot directory");
                    return None;
                }
                let filename = format!(
                    "alert_{}_{}.jpg",
                    rack_id,
                    chrono::Utc::now().format("%Y%m%d_%H%M%S")
                );
                dir.join(filename).to_str().map(String::from)
            });

        let event = AlertEvent::new(rack_id, result.color, snapshot_path);

        info!(
            rack_id = %rack_id,
            color = ?result.color,
            prev_color = ?previous_color,
            "Alert fired: {}",
            event.notification_body()
        );

        Some(event)
    }

    /// スナップショットディレクトリを返す
    pub fn snapshot_dir(&self) -> Option<&Path> {
        self.snapshot_dir.as_deref()
    }
}
