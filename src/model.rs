use chrono::{DateTime, Utc};
use opencv::core::Mat;
use serde::Serialize;

use crate::config::Roi;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LedColor {
    Green,
    Amber,
    Red,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LedMode {
    On,
    Off,
    Blinking,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct RackState {
    pub color: LedColor,
    pub mode: LedMode,
    pub green_ratio: f64,
    pub amber_ratio: f64,
    pub red_ratio: f64,
    pub anomaly_score: f64,
}

impl RackState {
    pub fn transitioned_from(&self, previous: &Self) -> bool {
        self.color != previous.color || self.mode != previous.mode
    }
}

#[derive(Debug)]
pub struct FrameDetection {
    pub timestamp: DateTime<Utc>,
    pub rack_state: RackState,
    pub frame: Mat,
}

#[derive(Debug, Clone, Serialize)]
pub struct AlertEvent {
    pub rack_id: String,
    pub detected_at: DateTime<Utc>,
    pub state: RackState,
    pub reason: String,
    pub capture_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DetectionLog {
    pub rack_id: String,
    pub detected_at: DateTime<Utc>,
    pub source: String,
    pub roi: Roi,
    pub state: RackState,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "event_type", content = "payload", rename_all = "snake_case")]
pub enum StreamEvent {
    Detection(DetectionLog),
    Alert(AlertEvent),
}
