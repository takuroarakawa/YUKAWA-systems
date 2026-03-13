pub mod opencv_detector;

use chrono::{DateTime, Utc};
use opencv::core::Mat;

use crate::{error::Result, model::FrameDetection};

pub trait VisualDetector {
    fn detect(&mut self) -> Result<FrameDetection>;
    fn save_anomaly_frame(
        &self,
        frame: &Mat,
        rack_id: &str,
        timestamp: DateTime<Utc>,
        capture_dir: &str,
    ) -> Result<String>;
}
