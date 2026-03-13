//! AADC Watchman - メイン監視ループ
//!
//! カメラ/画像ソースからLED状態を検知し、異常時には自律通知を実行する。

use anyhow::Result;
use tracing::{info, instrument};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

use aadc_watchman::{
    detection::OpencvLedDetector,
    models::{DetectionResult, LedColor},
    AlertEngine, LedDetector, NotificationService,
};

/// 監視ループの設定
#[derive(Debug, Clone)]
pub struct WatchConfig {
    /// 監視対象ラックID
    pub rack_id: String,
    /// 画像/動画ソース（パスまたは "camera:0"）
    pub source: String,
    /// 監視間隔（ミリ秒）
    pub poll_interval_ms: u64,
    /// ROI（オプション: x, y, width, height）
    pub roi: Option<(u32, u32, u32, u32)>,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::registry()
        .with(EnvFilter::from_default_env().add_directive("aadc_watchman=info".parse()?))
        .with(tracing_subscriber::fmt::layer())
        .init();

    let config = WatchConfig {
        rack_id: "RACK-001".to_string(),
        source: std::env::var("WATCHMAN_SOURCE").unwrap_or_else(|_| "camera:0".to_string()),
        poll_interval_ms: 1000,
        roi: None,
    };

    run_watch_loop(config).await
}

#[instrument(skip_all)]
async fn run_watch_loop(config: WatchConfig) -> Result<()> {
    let mut detector = OpencvLedDetector::new();
    detector.initialize(&config.source).await?;

    if let Some((x, y, w, h)) = config.roi {
        detector.set_roi(x, y, w, h);
    }

    let alert_engine = AlertEngine::new(std::env::var("SNAPSHOT_DIR").ok());
    let notifier = NotificationService::new(aadc_watchman::notification::ContactInfo {
        email: std::env::var("ALERT_EMAIL").ok(),
        phone: std::env::var("ALERT_PHONE").ok(),
    });

    let mut previous_color: Option<LedColor> = None;
    let mut interval = tokio::time::interval(
        std::time::Duration::from_millis(config.poll_interval_ms),
    );
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    info!(
        rack_id = %config.rack_id,
        source = %config.source,
        "Watchman started"
    );

    loop {
        interval.tick().await;

        let result = match detector.detect_led_state().await {
            Ok(r) => r,
            Err(e) => {
                tracing::error!(error = %e, "Detection failed");
                continue;
            }
        };

        log_detection(&config.rack_id, &result);

        if let Some(event) = alert_engine.evaluate(
            &config.rack_id,
            &result,
            previous_color,
        ) {
            if let Some(ref path) = event.snapshot_path {
                if let Err(e) = detector.save_snapshot(path) {
                    tracing::warn!(path = %path, error = %e, "Snapshot save failed");
                }
            }
            if let Err(e) = notifier.notify(&event).await {
                tracing::error!(error = %e, "Notification failed");
            }
        }

        previous_color = Some(result.color);
    }
}

fn log_detection(rack_id: &str, result: &DetectionResult) {
    let json = serde_json::json!({
        "rack_id": rack_id,
        "color": result.color.as_str(),
        "confidence": result.confidence,
        "blinking": result.blinking,
    });
    info!(detection = %json, "LED state");
}
