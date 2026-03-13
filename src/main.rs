mod config;
mod detection;
mod domain;
mod error;
mod notification;
mod surveillance;

use std::sync::Arc;

use tracing::{error, info};
use tracing_subscriber::{fmt, EnvFilter};

use config::AppConfig;
use detection::led_detector::OpenCvFrameSource;
use detection::traits::FrameSource;
use domain::rack::CameraSource;
use notification::email::SendGridNotifier;
use notification::traits::Notifier;
use notification::voice::TwilioVoiceNotifier;
use surveillance::engine::SurveillanceEngine;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .json()
        .init();

    info!(
        version = env!("CARGO_PKG_VERSION"),
        "AADC Watchman starting"
    );

    let config = load_config()?;

    let notifiers = build_notifiers(&config);
    info!(
        channels = notifiers.len(),
        "Notification channels registered"
    );

    let (shutdown_tx, _) = tokio::sync::watch::channel(false);
    let mut handles = Vec::new();

    for rack_config in &config.racks {
        let rack = rack_config.to_rack();
        let engine_config = config.surveillance.to_engine_config();
        let notifiers = notifiers.clone();
        let shutdown_rx = shutdown_tx.subscribe();

        let source: Box<dyn FrameSource> = match &rack.camera_source {
            CameraSource::Device(idx) => Box::new(OpenCvFrameSource::from_device(*idx)?),
            CameraSource::Uri(uri) => Box::new(OpenCvFrameSource::from_uri(uri)?),
        };

        let handle = tokio::task::spawn_blocking(move || {
            let rt = tokio::runtime::Handle::current();
            rt.block_on(async {
                let mut engine = SurveillanceEngine::new(engine_config, notifiers)
                    .expect("Failed to create surveillance engine");
                if let Err(e) = engine.run(&rack, source, shutdown_rx).await {
                    error!(rack_id = %rack.id, error = %e, "Surveillance engine error");
                }
            });
        });

        handles.push(handle);
    }

    tokio::signal::ctrl_c().await?;
    info!("Shutdown initiated (Ctrl+C)");
    let _ = shutdown_tx.send(true);

    for handle in handles {
        let _ = handle.await;
    }

    info!("AADC Watchman shut down cleanly");
    Ok(())
}

fn load_config() -> Result<AppConfig, Box<dyn std::error::Error>> {
    let config_path = std::env::var("WATCHMAN_CONFIG").ok();

    if let Some(path) = config_path {
        let content = std::fs::read_to_string(&path)?;
        let config: AppConfig = serde_json::from_str(&content)?;
        info!(path = %path, "Configuration loaded from file");
        Ok(config)
    } else {
        info!("No WATCHMAN_CONFIG set — using default configuration");
        Ok(AppConfig::default())
    }
}

fn build_notifiers(config: &AppConfig) -> Vec<Arc<dyn Notifier>> {
    let mut notifiers: Vec<Arc<dyn Notifier>> = Vec::new();

    if let Some(sg) = &config.notification.sendgrid {
        notifiers.push(Arc::new(SendGridNotifier::new(
            &sg.api_key,
            &sg.from_email,
            sg.to_emails.clone(),
        )));
        info!("SendGrid email notifier enabled");
    }

    if let Some(tw) = &config.notification.twilio {
        notifiers.push(Arc::new(TwilioVoiceNotifier::new(
            &tw.account_sid,
            &tw.auth_token,
            &tw.from_number,
            tw.to_numbers.clone(),
            &tw.twiml_base_url,
        )));
        info!("Twilio voice notifier enabled");
    }

    if notifiers.is_empty() {
        info!("No external notifiers configured — alerts will only be logged");
    }

    notifiers
}
