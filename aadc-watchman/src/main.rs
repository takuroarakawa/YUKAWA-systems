/// AADC Watchman — メインエントリーポイント
/// ナラティブ構成:
///   第1幕: 設定の読み込みと初期化
///   第2幕: 検知・通知パイプラインの起動
///   第3幕: 監視ループ (フレーム解析 -> アラート判定 -> 通知)
///   終幕:  シグナルハンドリングによるグレースフルシャットダウン

use anyhow::{Context, Result};
use std::time::Duration;
use tokio::{signal, sync::mpsc, time};
use tracing::{error, info, warn};
use tracing_subscriber::{fmt, prelude::*, EnvFilter};

mod alert;
mod domain;
mod notification;
mod vision;

use alert::{AlertConfig, AlertEngine};
use domain::{LedDetector, RackConfig, Roi};
use notification::{EmailNotifier, NotificationDispatcher, VoiceNotifier};
use vision::SimulatedDetector;

// ---------------------------------------------------------------------------
// 設定
// ---------------------------------------------------------------------------

/// 環境変数から読み込む監視システム設定
#[derive(Debug)]
struct WatchmanConfig {
    /// 監視フレームレート (ms単位のインターバル)
    poll_interval_ms: u64,
    /// アラートエンジン設定
    alert: AlertConfig,
    /// SendGrid API Key (環境変数: SENDGRID_API_KEY)
    sendgrid_api_key: Option<String>,
    /// 通知先メールアドレス (環境変数: ALERT_EMAIL_TO)
    alert_email_to: Option<String>,
    /// 送信元メールアドレス (環境変数: ALERT_EMAIL_FROM)
    alert_email_from: Option<String>,
    /// Twilio Account SID (環境変数: TWILIO_ACCOUNT_SID)
    twilio_account_sid: Option<String>,
    /// Twilio Auth Token (環境変数: TWILIO_AUTH_TOKEN)
    twilio_auth_token: Option<String>,
    /// 架電元番号 (環境変数: TWILIO_FROM_NUMBER)
    twilio_from_number: Option<String>,
    /// 架電先番号 (環境変数: TWILIO_TO_NUMBER)
    twilio_to_number: Option<String>,
    /// 異常発生率 シミュレーター用 (環境変数: ANOMALY_PROBABILITY, default: 0.1)
    anomaly_probability: f64,
}

impl WatchmanConfig {
    fn from_env() -> Self {
        Self {
            poll_interval_ms: std::env::var("POLL_INTERVAL_MS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(1000),
            alert: AlertConfig {
                consecutive_threshold: std::env::var("ALERT_CONSECUTIVE_THRESHOLD")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(2),
                capture_output_dir: std::env::var("CAPTURE_OUTPUT_DIR")
                    .unwrap_or_else(|_| "./captures".to_string()),
            },
            sendgrid_api_key: std::env::var("SENDGRID_API_KEY").ok(),
            alert_email_to: std::env::var("ALERT_EMAIL_TO").ok(),
            alert_email_from: std::env::var("ALERT_EMAIL_FROM").ok(),
            twilio_account_sid: std::env::var("TWILIO_ACCOUNT_SID").ok(),
            twilio_auth_token: std::env::var("TWILIO_AUTH_TOKEN").ok(),
            twilio_from_number: std::env::var("TWILIO_FROM_NUMBER").ok(),
            twilio_to_number: std::env::var("TWILIO_TO_NUMBER").ok(),
            anomaly_probability: std::env::var("ANOMALY_PROBABILITY")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.1),
        }
    }
}

// ---------------------------------------------------------------------------
// 監視対象のラック定義
// ---------------------------------------------------------------------------

/// 監視対象ラックの設定を返す。
/// 本番環境ではデータベースまたは設定ファイルから読み込む。
fn default_rack_configs() -> Vec<RackConfig> {
    vec![
        RackConfig::new("RACK-A01-U12", "Tokyo-DC1 / Zone-A", Roi::new(100, 80, 30, 30)),
        RackConfig::new("RACK-A02-U08", "Tokyo-DC1 / Zone-A", Roi::new(200, 80, 30, 30)),
        RackConfig::new("RACK-B01-U24", "Tokyo-DC1 / Zone-B", Roi::new(100, 200, 30, 30)),
        RackConfig::new("RACK-B02-U16", "Tokyo-DC1 / Zone-B", Roi::new(200, 200, 30, 30)),
    ]
}

// ---------------------------------------------------------------------------
// 通知ディスパッチャーのビルド
// ---------------------------------------------------------------------------

fn build_dispatcher(config: &WatchmanConfig) -> NotificationDispatcher {
    let mut notifiers: Vec<Box<dyn domain::Notifier>> = Vec::new();

    // SendGrid メール通知の設定
    match (
        config.sendgrid_api_key.as_ref(),
        config.alert_email_to.as_ref(),
        config.alert_email_from.as_ref(),
    ) {
        (Some(api_key), Some(to), Some(from)) => {
            match EmailNotifier::new(api_key, from, "AADC Watchman", to, None) {
                Ok(notifier) => {
                    info!("SendGridメール通知を有効化しました (宛先: {})", to);
                    notifiers.push(Box::new(notifier));
                }
                Err(e) => warn!("SendGridクライアントの初期化失敗: {}", e),
            }
        }
        _ => warn!(
            "SendGrid設定が不完全です。メール通知は無効です。\
            (SENDGRID_API_KEY, ALERT_EMAIL_TO, ALERT_EMAIL_FROM を設定してください)"
        ),
    }

    // Twilio Voice通知の設定
    match (
        config.twilio_account_sid.as_ref(),
        config.twilio_auth_token.as_ref(),
        config.twilio_from_number.as_ref(),
        config.twilio_to_number.as_ref(),
    ) {
        (Some(sid), Some(token), Some(from), Some(to)) => {
            match VoiceNotifier::new(sid, token, from, to, None, true) {
                Ok(notifier) => {
                    info!("Twilio音声通知を有効化しました (架電先: {})", to);
                    notifiers.push(Box::new(notifier));
                }
                Err(e) => warn!("Twilioクライアントの初期化失敗: {}", e),
            }
        }
        _ => warn!(
            "Twilio設定が不完全です。音声通知は無効です。\
            (TWILIO_ACCOUNT_SID, TWILIO_AUTH_TOKEN, TWILIO_FROM_NUMBER, TWILIO_TO_NUMBER を設定してください)"
        ),
    }

    if notifiers.is_empty() {
        warn!("アクティブな通知チャネルがありません。ログ出力のみで動作します。");
    }

    NotificationDispatcher::new(notifiers)
}

// ---------------------------------------------------------------------------
// メイン監視ループ
// ---------------------------------------------------------------------------

async fn run_watchman(
    config: WatchmanConfig,
    racks: Vec<RackConfig>,
    mut detector: Box<dyn LedDetector>,
    dispatcher: NotificationDispatcher,
) -> Result<()> {
    let poll_interval = Duration::from_millis(config.poll_interval_ms);
    let capture_dir = config.alert.capture_output_dir.clone();

    // アラートイベントのチャネル (検知 → 通知の疎結合パイプライン)
    let (alert_tx, alert_rx) = mpsc::channel::<domain::AlertEvent>(32);

    let mut alert_engine = AlertEngine::new(config.alert, alert_tx);

    // 通知ディスパッチループを独立したタスクで起動
    let dispatch_handle = tokio::spawn(dispatcher.run_dispatch_loop(alert_rx));

    info!(
        rack_count = racks.len(),
        poll_interval_ms = config.poll_interval_ms,
        "═══ AADC Watchman 監視ループ開始 ═══"
    );

    let mut interval = time::interval(poll_interval);
    let mut frame_num: u64 = 0;

    loop {
        tokio::select! {
            // 定周期でフレームを処理
            _ = interval.tick() => {
                frame_num += 1;

                // フレーム解析
                let observations = match detector.detect_frame(&racks).await {
                    Ok(obs) => obs,
                    Err(e) => {
                        error!(frame = frame_num, error = %e, "フレーム解析に失敗しました");
                        continue;
                    }
                };

                // 構造化ログ出力 (Flutter Dashboard WebSocket連携の礎)
                for obs in &observations {
                    if obs.color.is_anomalous() {
                        // 異常キャプチャを保存
                        match detector.capture_anomaly(obs, &capture_dir).await {
                            Ok(path) => {
                                // 観測データに保存パスを付与してログ出力
                                let mut obs_with_capture = obs.clone();
                                obs_with_capture.capture_path = Some(path);
                                match serde_json::to_string(&obs_with_capture) {
                                    Ok(json) => info!(frame = frame_num, observation = json, "異常観測を記録しました"),
                                    Err(e) => warn!("観測データのシリアライズ失敗: {}", e),
                                }
                            }
                            Err(e) => {
                                warn!(rack_id = obs.rack_id, error = %e, "キャプチャ保存失敗");
                                match serde_json::to_string(obs) {
                                    Ok(json) => info!(frame = frame_num, observation = json, "異常観測を記録しました"),
                                    Err(e) => warn!("観測データのシリアライズ失敗: {}", e),
                                }
                            }
                        }
                    } else {
                        match serde_json::to_string(obs) {
                            Ok(json) => tracing::debug!(frame = frame_num, observation = json),
                            Err(e) => warn!("観測データのシリアライズ失敗: {}", e),
                        }
                    }
                }

                // アラートエンジンへ観測結果を渡す
                alert_engine.process_observations(&observations).await;

                // 10フレームごとに全ラック状態サマリーを出力
                if frame_num % 10 == 0 {
                    let summary = alert_engine.state_summary();
                    match serde_json::to_string(&summary) {
                        Ok(json) => info!(frame = frame_num, rack_summary = json, "状態サマリー"),
                        Err(e) => warn!("サマリーのシリアライズ失敗: {}", e),
                    }
                }
            }

            // Ctrl+C / SIGTERMによるグレースフルシャットダウン
            _ = signal::ctrl_c() => {
                info!("シャットダウンシグナルを受信しました。監視ループを停止します...");
                break;
            }
        }
    }

    // dispatch_loopのチャネルが閉じられるのを待つ
    drop(alert_engine); // alert_txをdropしてチャネルを閉じる
    if let Err(e) = dispatch_handle.await {
        warn!("ディスパッチタスクの終了エラー: {}", e);
    }

    info!("═══ AADC Watchman 正常終了 ═══");
    Ok(())
}

// ---------------------------------------------------------------------------
// エントリーポイント
// ---------------------------------------------------------------------------

#[tokio::main]
async fn main() -> Result<()> {
    // .env ファイルから環境変数を読み込む (存在しない場合は無視)
    let _ = dotenvy::dotenv();

    // 構造化ログの初期化
    // RUST_LOG=info (デフォルト), RUST_LOG=debug でデバッグ情報を表示
    // JSON_LOG=1 を設定するとFlutter連携に適したJSON形式で出力
    if std::env::var("JSON_LOG").as_deref() == Ok("1") {
        tracing_subscriber::registry()
            .with(EnvFilter::from_default_env().add_directive("aadc_watchman=info".parse()?))
            .with(fmt::layer().json())
            .init();
    } else {
        tracing_subscriber::registry()
            .with(EnvFilter::from_default_env().add_directive("aadc_watchman=info".parse()?))
            .with(fmt::layer().with_target(true).with_level(true))
            .init();
    }

    info!(
        "╔══════════════════════════════════════════════╗\n\
         ║     AADC Watchman v{}                      ║\n\
         ║     YUKAWA LLC — Autonomous AI Data Center   ║\n\
         ╚══════════════════════════════════════════════╝",
        env!("CARGO_PKG_VERSION")
    );

    let config = WatchmanConfig::from_env();
    info!(config = ?config, "設定を読み込みました");

    let racks = default_rack_configs();
    info!(rack_count = racks.len(), "監視対象ラックを設定しました");

    // 検知器の選択
    // `--features vision` でビルドした場合はOpenCVDetectorを使用可能
    #[cfg(feature = "vision")]
    let detector: Box<dyn LedDetector> = {
        let source = std::env::var("CAMERA_SOURCE").unwrap_or_else(|_| "0".to_string());
        info!(source = source, "OpenCV検知器を使用します");
        Box::new(vision::OpenCvDetector::new(source)?)
    };

    #[cfg(not(feature = "vision"))]
    let detector: Box<dyn LedDetector> = {
        info!(
            anomaly_probability = config.anomaly_probability,
            "シミュレーター検知器を使用します (OpenCV未有効: --features vision でリアルカメラを使用)"
        );
        Box::new(SimulatedDetector::new(config.anomaly_probability))
    };

    let dispatcher = build_dispatcher(&config);

    run_watchman(config, racks, detector, dispatcher)
        .await
        .context("監視ループで致命的なエラーが発生しました")
}
