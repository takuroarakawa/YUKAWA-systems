use chrono::Utc;
use opencv::core::Mat;
use opencv::imgcodecs;
use std::path::{Path, PathBuf};
use tracing::info;

use crate::error::WatchmanError;

/// Saves anomaly frames to disk for forensic review and alert attachment.
pub struct AnomalyCapture {
    output_dir: PathBuf,
}

impl AnomalyCapture {
    pub fn new(output_dir: impl AsRef<Path>) -> Result<Self, WatchmanError> {
        let output_dir = output_dir.as_ref().to_path_buf();
        std::fs::create_dir_all(&output_dir).map_err(|e| {
            WatchmanError::Io(format!(
                "Failed to create capture directory {}: {}",
                output_dir.display(),
                e
            ))
        })?;
        Ok(Self { output_dir })
    }

    /// Save a frame as a timestamped JPEG. Returns the file path.
    pub fn save_frame(
        &self,
        frame: &Mat,
        rack_id: &str,
        roi_label: &str,
    ) -> Result<String, WatchmanError> {
        let timestamp = Utc::now().format("%Y%m%d_%H%M%S_%3f");
        let filename = format!("{}_{}_{}.jpg", rack_id, roi_label, timestamp);
        let path = self.output_dir.join(&filename);
        let path_str = path.to_string_lossy().to_string();

        let params = opencv::core::Vector::<i32>::from_iter([
            imgcodecs::IMWRITE_JPEG_QUALITY,
            95,
        ]);

        imgcodecs::imwrite(&path_str, frame, &params)?;

        info!(
            rack_id = %rack_id,
            roi = %roi_label,
            path = %path_str,
            "Anomaly frame captured"
        );

        Ok(path_str)
    }
}
