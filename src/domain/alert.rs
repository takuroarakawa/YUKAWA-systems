use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::led::LedState;

/// Severity classification for alerts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AlertSeverity {
    Warning,
    Critical,
}

impl std::fmt::Display for AlertSeverity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AlertSeverity::Warning => write!(f, "WARNING"),
            AlertSeverity::Critical => write!(f, "CRITICAL"),
        }
    }
}

/// An alert event fired when an anomaly is detected.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlertEvent {
    pub id: String,
    pub rack_id: String,
    pub roi_label: String,
    pub severity: AlertSeverity,
    pub previous_state: Option<LedState>,
    pub current_state: LedState,
    pub timestamp: DateTime<Utc>,
    pub capture_path: Option<String>,
    pub message: String,
}

impl AlertEvent {
    pub fn new(
        rack_id: impl Into<String>,
        roi_label: impl Into<String>,
        severity: AlertSeverity,
        previous_state: Option<LedState>,
        current_state: LedState,
    ) -> Self {
        let rack_id = rack_id.into();
        let roi_label = roi_label.into();
        let timestamp = Utc::now();
        let message = format!(
            "[{}] Rack {} / {} — LED state: {} | Detected at {}",
            severity,
            rack_id,
            roi_label,
            current_state,
            timestamp.format("%Y-%m-%d %H:%M:%S UTC"),
        );

        Self {
            id: Uuid::new_v4().to_string(),
            rack_id,
            roi_label,
            severity,
            previous_state,
            current_state,
            timestamp,
            capture_path: None,
            message,
        }
    }

    pub fn with_capture(mut self, path: impl Into<String>) -> Self {
        self.capture_path = Some(path.into());
        self
    }
}
