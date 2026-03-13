use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use tokio::sync::mpsc;
use tracing::{error, info, warn};

use crate::detection::capture::AnomalyCapture;
use crate::detection::led_detector::{BlinkDetector, HsvLedDetector};
use crate::detection::traits::{FrameSource, LedDetector};
use crate::domain::alert::{AlertEvent, AlertSeverity};
use crate::domain::led::{LedColor, LedState};
use crate::domain::rack::{LedObservation, Rack, RackSnapshot};
use crate::notification::traits::Notifier;

/// Configuration for the surveillance engine.
pub struct SurveillanceConfig {
    pub frame_interval: Duration,
    pub capture_dir: String,
    /// Consecutive anomaly frames before firing an alert (debounce).
    pub alert_threshold: u32,
}

impl Default for SurveillanceConfig {
    fn default() -> Self {
        Self {
            frame_interval: Duration::from_millis(500),
            capture_dir: "captures".to_string(),
            alert_threshold: 3,
        }
    }
}

/// The core surveillance engine: a continuous loop that reads frames,
/// detects LED anomalies, and dispatches alerts to all registered notifiers.
pub struct SurveillanceEngine {
    config: SurveillanceConfig,
    detector: HsvLedDetector,
    capture: AnomalyCapture,
    notifiers: Vec<Arc<dyn Notifier>>,
    /// Tracks previous LED state per (rack_id, roi_label) for change detection.
    state_map: HashMap<String, LedState>,
    /// Tracks consecutive anomaly counts per key for debouncing.
    anomaly_counts: HashMap<String, u32>,
    /// Blink detectors per ROI key.
    blink_detectors: HashMap<String, BlinkDetector>,
}

impl SurveillanceEngine {
    pub fn new(
        config: SurveillanceConfig,
        notifiers: Vec<Arc<dyn Notifier>>,
    ) -> Result<Self, crate::error::WatchmanError> {
        let capture = AnomalyCapture::new(&config.capture_dir)?;
        Ok(Self {
            config,
            detector: HsvLedDetector::default(),
            capture,
            notifiers,
            state_map: HashMap::new(),
            anomaly_counts: HashMap::new(),
            blink_detectors: HashMap::new(),
        })
    }

    /// Run the surveillance loop for a single rack.
    /// This is designed to be spawned as a Tokio task per rack.
    pub async fn run(
        &mut self,
        rack: &Rack,
        mut source: Box<dyn FrameSource>,
        mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
    ) -> Result<(), crate::error::WatchmanError> {
        info!(rack_id = %rack.id, location = %rack.location, "Surveillance started");

        let (alert_tx, mut alert_rx) = mpsc::channel::<AlertEvent>(64);

        let notifiers = self.notifiers.clone();
        let notification_handle = tokio::spawn(async move {
            while let Some(event) = alert_rx.recv().await {
                let event_json = serde_json::to_string_pretty(&event).unwrap_or_default();
                info!(
                    alert_id = %event.id,
                    rack_id = %event.rack_id,
                    severity = %event.severity,
                    "Alert dispatched:\n{}",
                    event_json
                );

                for notifier in &notifiers {
                    let channel = notifier.channel_name().to_string();
                    if let Err(e) = notifier.notify(&event).await {
                        error!(
                            channel = %channel,
                            error = %e,
                            "Notification delivery failed"
                        );
                    }
                }
            }
        });

        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        info!(rack_id = %rack.id, "Shutdown signal received");
                        break;
                    }
                }
                _ = tokio::time::sleep(self.config.frame_interval) => {
                    match source.next_frame() {
                        Ok(Some(frame)) => {
                            let snapshot = self.analyze_frame(rack, &frame)?;
                            self.process_snapshot(rack, &frame, &snapshot, &alert_tx).await?;
                        }
                        Ok(None) => {
                            warn!(rack_id = %rack.id, "Frame source exhausted");
                            break;
                        }
                        Err(e) => {
                            error!(rack_id = %rack.id, error = %e, "Frame acquisition failed");
                            tokio::time::sleep(Duration::from_secs(1)).await;
                        }
                    }
                }
            }
        }

        drop(alert_tx);
        let _ = notification_handle.await;
        source.release()?;
        info!(rack_id = %rack.id, "Surveillance stopped");

        Ok(())
    }

    fn analyze_frame(
        &mut self,
        rack: &Rack,
        frame: &opencv::core::Mat,
    ) -> Result<RackSnapshot, crate::error::WatchmanError> {
        let mut observations = Vec::with_capacity(rack.led_rois.len());

        for roi in &rack.led_rois {
            let mut state = self.detector.detect(frame, roi)?;

            let key = format!("{}:{}", rack.id, roi.label);
            let blink = self
                .blink_detectors
                .entry(key)
                .or_insert_with(|| BlinkDetector::new(10));

            let activity = blink.observe(state.color != LedColor::Unknown);
            state.activity = activity;

            observations.push(LedObservation {
                roi_label: roi.label.clone(),
                state,
                pixel_ratio: 0.0,
            });
        }

        Ok(RackSnapshot {
            rack_id: rack.id.clone(),
            timestamp: Utc::now(),
            led_states: observations,
        })
    }

    async fn process_snapshot(
        &mut self,
        rack: &Rack,
        frame: &opencv::core::Mat,
        snapshot: &RackSnapshot,
        alert_tx: &mpsc::Sender<AlertEvent>,
    ) -> Result<(), crate::error::WatchmanError> {
        for obs in &snapshot.led_states {
            let key = format!("{}:{}", rack.id, obs.roi_label);

            if obs.state.requires_alert() {
                let count = self.anomaly_counts.entry(key.clone()).or_insert(0);
                *count += 1;

                if *count >= self.config.alert_threshold {
                    let previous = self.state_map.get(&key).copied();
                    let already_alerted = previous
                        .map(|p| p.requires_alert())
                        .unwrap_or(false);

                    if !already_alerted || previous != Some(obs.state) {
                        let severity = match obs.state.color {
                            LedColor::Red => AlertSeverity::Critical,
                            _ => AlertSeverity::Warning,
                        };

                        let mut event = AlertEvent::new(
                            &rack.id,
                            &obs.roi_label,
                            severity,
                            previous,
                            obs.state,
                        );

                        if let Ok(path) =
                            self.capture.save_frame(frame, &rack.id, &obs.roi_label)
                        {
                            event = event.with_capture(path);
                        }

                        if let Err(e) = alert_tx.send(event).await {
                            error!(error = %e, "Alert channel send failed");
                        }
                    }

                    self.state_map.insert(key, obs.state);
                    // Don't reset counter — keep in alerted state.
                }
            } else {
                self.anomaly_counts.insert(key.clone(), 0);
                if let Some(prev) = self.state_map.get(&key) {
                    if prev.requires_alert() {
                        info!(
                            rack_id = %rack.id,
                            roi = %obs.roi_label,
                            state = %obs.state,
                            "LED recovered to normal"
                        );
                    }
                }
                self.state_map.insert(key, obs.state);
            }
        }

        Ok(())
    }
}
