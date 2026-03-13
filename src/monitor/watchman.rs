use std::{sync::Arc, time::Duration};

use chrono::{DateTime, Utc};
use tokio::task::JoinSet;

use crate::{
    config::WatchmanConfig,
    detector::VisualDetector,
    error::Result,
    model::{AlertEvent, DetectionLog, FrameDetection, LedColor, RackState},
    notifier::{AlertNotifier, VoiceAlerter},
    sink::EventSink,
};

pub struct Watchman<D: VisualDetector> {
    config: WatchmanConfig,
    detector: D,
    notifier: Arc<dyn AlertNotifier>,
    voice_alerter: Arc<dyn VoiceAlerter>,
    sinks: Vec<Arc<dyn EventSink>>,
    last_state: Option<RackState>,
    last_alert_at: Option<DateTime<Utc>>,
}

impl<D: VisualDetector> Watchman<D> {
    pub fn new(
        config: WatchmanConfig,
        detector: D,
        notifier: Arc<dyn AlertNotifier>,
        voice_alerter: Arc<dyn VoiceAlerter>,
        sinks: Vec<Arc<dyn EventSink>>,
    ) -> Self {
        Self {
            config,
            detector,
            notifier,
            voice_alerter,
            sinks,
            last_state: None,
            last_alert_at: None,
        }
    }

    pub async fn run(&mut self) -> Result<()> {
        let mut ticker = tokio::time::interval(Duration::from_millis(self.config.poll_interval_ms));

        loop {
            ticker.tick().await;

            let detection = self.detector.detect()?;
            let log = self.build_detection_log(&detection);
            self.publish_detection(log).await;

            let state_changed = self
                .last_state
                .as_ref()
                .is_some_and(|previous| detection.rack_state.transitioned_from(previous));
            let non_green = detection.rack_state.color != LedColor::Green;
            let threshold_exceeded =
                detection.rack_state.anomaly_score >= self.config.alert_score_threshold;
            let should_alert = non_green || threshold_exceeded || state_changed;
            let cooldown_ready = self.can_emit_alert(detection.timestamp);

            if should_alert && cooldown_ready {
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

                let (notify_result, voice_result, sink_result) = tokio::join!(
                    self.notifier.notify(&event),
                    self.voice_alerter.alert(&event),
                    self.publish_alert(event.clone()),
                );
                if let Err(error) = notify_result {
                    eprintln!("notification failure: {error}");
                }
                if let Err(error) = voice_result {
                    eprintln!("voice alert failure: {error}");
                }
                if let Err(error) = sink_result {
                    eprintln!("event sink alert publish failure: {error}");
                }
                self.last_alert_at = Some(detection.timestamp);
            } else if should_alert {
                eprintln!(
                    "alert suppressed by cooldown: rack_id={}, cooldown_ms={}",
                    self.config.rack_id, self.config.alert_cooldown_ms
                );
            }

            self.last_state = Some(detection.rack_state);
        }
    }

    fn build_detection_log(&self, detection: &FrameDetection) -> DetectionLog {
        DetectionLog {
            rack_id: self.config.rack_id.clone(),
            detected_at: detection.timestamp,
            source: self.config.source_label(),
            roi: self.config.roi,
            state: detection.rack_state,
        }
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

    fn can_emit_alert(&self, now: DateTime<Utc>) -> bool {
        let Some(last_alert_at) = self.last_alert_at else {
            return true;
        };
        let elapsed_ms = now.signed_duration_since(last_alert_at).num_milliseconds();
        elapsed_ms >= self.config.alert_cooldown_ms as i64
    }

    async fn publish_detection(&self, log: DetectionLog) {
        let mut tasks = JoinSet::new();
        for sink in &self.sinks {
            let sink = Arc::clone(sink);
            let cloned_log = log.clone();
            tasks.spawn(async move { sink.publish_detection(&cloned_log).await });
        }

        while let Some(result) = tasks.join_next().await {
            match result {
                Ok(Ok(())) => {}
                Ok(Err(error)) => eprintln!("event sink detection publish failure: {error}"),
                Err(join_error) => eprintln!("event sink task join failure: {join_error}"),
            }
        }
    }

    async fn publish_alert(&self, event: AlertEvent) -> Result<()> {
        let mut tasks = JoinSet::new();
        for sink in &self.sinks {
            let sink = Arc::clone(sink);
            let cloned_event = event.clone();
            tasks.spawn(async move { sink.publish_alert(&cloned_event).await });
        }

        while let Some(result) = tasks.join_next().await {
            match result {
                Ok(Ok(())) => {}
                Ok(Err(error)) => eprintln!("event sink alert publish failure: {error}"),
                Err(join_error) => eprintln!("event sink task join failure: {join_error}"),
            }
        }
        Ok(())
    }
}
