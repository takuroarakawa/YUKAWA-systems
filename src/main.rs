mod config;
mod detector;
mod error;
mod model;
mod monitor;
mod notifier;
mod sink;

use std::sync::Arc;

use config::WatchmanConfig;
use detector::opencv_detector::OpenCvDetector;
use error::Result;
use monitor::watchman::Watchman;
use notifier::{
    http_clients::{HttpNotificationClient, TwilioVoiceStubClient},
    AlertNotifier, NoopNotifier, NoopVoiceAlerter, VoiceAlerter,
};
use sink::{http_sink::HttpEventSink, EventSink, StructuredStdoutSink};

#[tokio::main]
async fn main() -> Result<()> {
    let config = WatchmanConfig::from_env()?;
    let detector = OpenCvDetector::new(&config)?;

    let notifier: Arc<dyn AlertNotifier> = match &config.notification_endpoint {
        Some(endpoint) => Arc::new(HttpNotificationClient::new(
            endpoint.clone(),
            config.notification_api_key.clone(),
            config.notification_contact.clone(),
        )),
        None => Arc::new(NoopNotifier),
    };

    let voice_alerter: Arc<dyn VoiceAlerter> = match &config.voice_endpoint {
        Some(endpoint) => Arc::new(TwilioVoiceStubClient::new(
            endpoint.clone(),
            config.voice_auth_token.clone(),
            config.voice_to.clone(),
            config.voice_from.clone(),
        )),
        None => Arc::new(NoopVoiceAlerter),
    };

    let mut sinks: Vec<Arc<dyn EventSink>> = vec![Arc::new(StructuredStdoutSink)];
    if let Some(endpoint) = &config.event_sink_endpoint {
        sinks.push(Arc::new(HttpEventSink::new(
            endpoint.clone(),
            config.event_sink_api_key.clone(),
        )));
    }

    let mut watchman = Watchman::new(config, detector, notifier, voice_alerter, sinks);
    watchman.run().await
}
