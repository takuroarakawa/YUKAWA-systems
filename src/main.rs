mod config;
mod detection;
mod error;
mod notification;
mod types;
mod watchman;

use config::AppConfig;
use detection::{FrameSource, HsvLedDetector};
use error::AppResult;
use notification::{HttpNotificationClient, JsonStdoutPublisher, TwilioVoiceStub};
use watchman::Watchman;

#[tokio::main]
async fn main() -> AppResult<()> {
    let config = AppConfig::from_env()?;
    let frame_source = FrameSource::open(&config.capture_source)?;
    let detector = HsvLedDetector::new(config.thresholds.clone());
    let notifier = HttpNotificationClient::new(config.notification.clone());
    let voice_gateway = TwilioVoiceStub::new(config.voice.clone());
    let publisher = JsonStdoutPublisher;

    let mut watchman = Watchman::new(
        config,
        detector,
        notifier,
        voice_gateway,
        publisher,
        frame_source,
    );

    watchman.run().await
}
