use serde::{Deserialize, Serialize};

use super::led::{LedRoi, LedState};

/// Physical server rack with associated LED monitoring points.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rack {
    pub id: String,
    pub location: String,
    pub camera_source: CameraSource,
    pub led_rois: Vec<LedRoi>,
}

impl Rack {
    pub fn new(
        id: impl Into<String>,
        location: impl Into<String>,
        camera_source: CameraSource,
        led_rois: Vec<LedRoi>,
    ) -> Self {
        Self {
            id: id.into(),
            location: location.into(),
            camera_source,
            led_rois,
        }
    }
}

/// Source for camera video feed — either a device index or a file/stream URI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum CameraSource {
    Device(i32),
    Uri(String),
}

/// Snapshot of a rack's LED states at a point in time.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RackSnapshot {
    pub rack_id: String,
    pub timestamp: chrono::DateTime<chrono::Utc>,
    pub led_states: Vec<LedObservation>,
}

/// Single LED observation within a rack snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LedObservation {
    pub roi_label: String,
    pub state: LedState,
    pub pixel_ratio: f64,
}
