use std::{sync::Arc, time::Duration};

use crate::{
    config::WatchmanConfig,
    detector::VisualDetector,
    error::Result,
    model::{AlertEvent, DetectionLog, FrameDetection, LedColor, RackState},
    notifier::{AlertNotifier, VoiceAlerter},
};

pub struct Watchman<D: VisualDetector> {
    config: WatchmanConfig,
    detector: D,
    notifier: Arc<dyn AlertNotifier>,
    voice_alerter: Arc<dyn VoiceAlerter>,
    last_state: Option<RackState>,
}

impl<D: VisualDetector> Watchman<D> {
    pub fn new(
        config: WatchmanConfig,
        detector: D,
        notifier: Arc<dyn AlertNotifier>,
        voice_alerter: Arc<dyn VoiceAlerter>,
    ) -> Self {
        Self {
            config,
            detector,
            notifier,
            voice_alerter,
            last_state: None,
        }
    }

    pub async fn run(&mut self) -> Result<()> {
        let mut ticker = tokio::time::interval(Duration::from_millis(self.config.poll_interval_ms));

        loop {
            ticker.tick().await;

            let detection = self.detector.detect()?;
            self.log_detection(&detection)?;

            let state_changed = self
                .last_state
                .as_ref()
                .is_some_and(|previous| detection.rack_state.transitioned_from(previous));
            let non_green = detection.rack_state.color != LedColor::Green;
            let threshold_exceeded =
                detection.rack_state.anomaly_score >= self.config.alert_score_threshold;
            let should_alert = non_green || threshold_exceeded || state_changed;

            if should_alert {
                let reason = self.build_reason(non_green, threshold_exceeded, state_changed);
                let capture_path = self
                    .detector
                    .save_anomaly_frame(
                        &detection.frame,
                        &self.config.rack_id,
                        detection.timestamp,
                        &self.config.capture_dir,
                    )
                    .ok();

                let event = AlertEvent {
                    rack_id: self.config.rack_id.clone(),
                    detected_at: detection.timestamp,
                    state: detection.rack_state,
                    reason,
                    capture_path,
                };

                let (notify_result, voice_result) = tokio::join!(
                    self.notifier.notify(&event),
                    self.voice_alerter.alert(&event)
                );
                if let Err(error) = notify_result {
                    eprintln!("notification failure: {error}");
                }
                if let Err(error) = voice_result {
                    eprintln!("voice alert failure: {error}");
                }
            }

            self.last_state = Some(detection.rack_state);
        }
    }

    fn log_detection(&self, detection: &FrameDetection) -> Result<()> {
        let log = DetectionLog {
            rack_id: self.config.rack_id.clone(),
            detected_at: detection.timestamp,
            source: self.config.source_label(),
            roi: self.config.roi,
            state: detection.rack_state,
        };
        println!("{}", serde_json::to_string(&log)?);
        Ok(())
    }

    fn build_reason(
        &self,
        non_green: bool,
        threshold_exceeded: bool,
        state_changed: bool,
    ) -> String {
        let mut reasons = Vec::new();
        if non_green {
            reasons.push("non-green-status");
        }
        if threshold_exceeded {
            reasons.push("threshold-exceeded");
        }
        if state_changed {
            reasons.push("state-transition");
        }
        reasons.join(",")
    }
}
