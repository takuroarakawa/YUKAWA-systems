/// シミュレーター実装: OpenCVなしでも動作する検知モジュール。
/// ナラティブ: CI環境・開発初期段階での「舞台稽古」として機能する。
/// 実際の映像の代わりに確率的なLED状態変化をシミュレートする。

use anyhow::Result;
use async_trait::async_trait;
use chrono::Utc;
use rand::Rng;
use std::collections::HashMap;
use std::path::Path;
use tokio::fs;
use tracing::{debug, info};

use crate::domain::{LedColor, LedDetector, LedObservation, LedPattern, RackConfig};

/// 疑似乱数でLED状態を生成するシミュレーター。
/// 設定可能な異常発生率によりシナリオテストが可能。
pub struct SimulatedDetector {
    /// 各ラックの前回状態キャッシュ (ラックID -> LedColor)
    state_cache: HashMap<String, LedColor>,
    /// 異常状態への遷移確率 (0.0-1.0)
    anomaly_probability: f64,
    /// フレームカウンター
    frame_count: u64,
}

impl SimulatedDetector {
    pub fn new(anomaly_probability: f64) -> Self {
        info!(
            anomaly_prob = anomaly_probability,
            "シミュレーター検知器を初期化しました"
        );
        Self {
            state_cache: HashMap::new(),
            anomaly_probability,
            frame_count: 0,
        }
    }

    fn generate_led_state(&self, rack_id: &str) -> (LedColor, LedPattern, [f32; 3]) {
        let mut rng = rand::rng();
        let roll: f64 = rng.random();

        let (color, h, s, v) = if roll < self.anomaly_probability * 0.3 {
            // 重篤異常: Red
            (LedColor::Red, rng.random_range(0.0_f32..15.0), rng.random_range(0.7_f32..1.0), rng.random_range(0.6_f32..1.0))
        } else if roll < self.anomaly_probability {
            // 軽度警告: Amber
            (LedColor::Amber, rng.random_range(15.0_f32..40.0), rng.random_range(0.6_f32..1.0), rng.random_range(0.5_f32..0.9))
        } else {
            // 正常: Green
            (LedColor::Green, rng.random_range(40.0_f32..80.0), rng.random_range(0.5_f32..1.0), rng.random_range(0.4_f32..1.0))
        };

        let pattern = match color {
            LedColor::Red => {
                if rng.random_bool(0.4) {
                    LedPattern::Blinking { hz: 2 }
                } else {
                    LedPattern::On
                }
            }
            LedColor::Amber => LedPattern::Blinking { hz: 1 },
            LedColor::Green => LedPattern::On,
            LedColor::Unknown => LedPattern::Off,
        };

        debug!(rack_id = rack_id, color = ?color, h, s, v, "LED状態を生成しました");
        (color, pattern, [h, s, v])
    }
}

#[async_trait]
impl LedDetector for SimulatedDetector {
    async fn detect_frame(&mut self, racks: &[RackConfig]) -> Result<Vec<LedObservation>> {
        self.frame_count += 1;
        let mut observations = Vec::with_capacity(racks.len());

        for rack in racks {
            let (color, pattern, hsv_mean) = self.generate_led_state(&rack.rack_id);
            self.state_cache.insert(rack.rack_id.clone(), color);

            let obs = LedObservation::new(&rack.rack_id, color, pattern, hsv_mean);
            observations.push(obs);
        }

        debug!(
            frame = self.frame_count,
            rack_count = observations.len(),
            "フレーム解析完了"
        );
        Ok(observations)
    }

    async fn capture_anomaly(&self, observation: &LedObservation, output_dir: &str) -> Result<String> {
        // シミュレーターでは実際の画像の代わりにJSONメタデータを保存する
        let dir = Path::new(output_dir);
        fs::create_dir_all(dir).await?;

        let filename = format!(
            "{}/{}_{}_{}.json",
            output_dir,
            observation.rack_id.replace('/', "_"),
            observation.color.as_str().split_whitespace().next().unwrap_or("unknown"),
            Utc::now().format("%Y%m%d_%H%M%S%3f"),
        );

        let metadata = serde_json::to_string_pretty(observation)?;
        fs::write(&filename, metadata).await?;

        info!(path = filename, rack_id = observation.rack_id, "異常キャプチャを保存しました");
        Ok(filename)
    }
}
