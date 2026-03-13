use crate::config::AppConfig;
use crate::detection::{persist_alert_frame, FrameSource, VisionDetector};
use crate::error::AppResult;
use crate::notification::{EventPublisher, NotificationSink, VoiceAlertGateway};
use crate::types::{AlertEvent, DetectionSample, LedColor};
use chrono::Utc;
use std::collections::HashMap;
use tokio::time::{sleep, Duration};

pub struct Watchman<D, N, V, P> {
    config: AppConfig,
    detector: D,
    notifier: N,
    voice_gateway: V,
    publisher: P,
    frame_source: FrameSource,
    last_observations: HashMap<String, (LedColor, bool)>,
    frame_index: u64,
}

impl<D, N, V, P> Watchman<D, N, V, P>
where
    D: VisionDetector,
    N: NotificationSink,
    V: VoiceAlertGateway,
    P: EventPublisher,
{
    pub fn new(
        config: AppConfig,
        detector: D,
        notifier: N,
        voice_gateway: V,
        publisher: P,
        frame_source: FrameSource,
    ) -> Self {
        Self {
            config,
            detector,
            notifier,
            voice_gateway,
            publisher,
            frame_source,
            last_observations: HashMap::new(),
            frame_index: 0,
        }
    }

    pub async fn run(&mut self) -> AppResult<()> {
        loop {
            if let Some(max_iterations) = self.config.max_iterations {
                if self.frame_index >= max_iterations {
                    break;
                }
            }

            let Some(frame) = self.frame_source.read()? else {
                sleep(Duration::from_millis(self.config.poll_interval_ms)).await;
                continue;
            };

            self.frame_index += 1;
            let captured_at = Utc::now();
            let source_name = self.config.capture_source.label();
            let rack_profiles = self.config.rack_profiles.clone();

            for rack in &rack_profiles {
                let sample = self.detector.analyze(
                    &frame,
                    rack,
                    &crate::types::FrameContext {
                        source_name: source_name.clone(),
                        captured_at,
                        frame_index: self.frame_index,
                    },
                )?;

                self.publisher.publish_detection(&sample).await?;

                if let Some(event) = self.maybe_create_alert(&frame, &sample)? {
                    let should_notify = !event.current_color.is_nominal() || event.is_blinking;
                    self.publisher.publish_alert(&event).await?;
                    if should_notify {
                        let notify_future = self.notifier.notify(&event);
                        let call_future = self.voice_gateway.trigger_call(&event);
                        let (notify_result, call_result) = tokio::join!(notify_future, call_future);
                        notify_result?;
                        call_result?;
                    }
                }
            }

            sleep(Duration::from_millis(self.config.poll_interval_ms)).await;
        }

        Ok(())
    }

    fn maybe_create_alert(
        &mut self,
        frame: &opencv::prelude::Mat,
        sample: &DetectionSample,
    ) -> AppResult<Option<AlertEvent>> {
        let previous = self.last_observations.insert(
            sample.rack_id.clone(),
            (sample.color.clone(), sample.is_blinking),
        );

        let status_changed = previous
            .as_ref()
            .map(|(color, is_blinking)| {
                color != &sample.color || *is_blinking != sample.is_blinking
            })
            .unwrap_or(true);
        let anomalous = !sample.color.is_nominal() || sample.is_blinking;
        if !status_changed {
            return Ok(None);
        }

        let mut event = AlertEvent::from_sample(sample, previous.map(|(color, _)| color));
        if anomalous {
            let capture_path = persist_alert_frame(
                frame,
                &self.config.alert_directory,
                &sample.rack_id,
                &sample.color,
                &sample.captured_at,
            )?;
            event.capture_path = Some(capture_path);
        }

        Ok(Some(event))
    }
}
