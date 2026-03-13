use crate::domain::led::{LedRoi, LedState};
use crate::error::WatchmanError;
use opencv::core::Mat;

/// Trait abstracting LED detection strategies.
/// Implementations can swap HSV analysis for ML-based detection in the future.
pub trait LedDetector: Send + Sync {
    /// Analyze a single ROI within the frame and return the detected LED state.
    fn detect(&self, frame: &Mat, roi: &LedRoi) -> Result<LedState, WatchmanError>;
}

/// Trait for frame acquisition from various sources (camera, file, stream).
pub trait FrameSource: Send {
    /// Grab the next frame. Returns `None` when the source is exhausted.
    fn next_frame(&mut self) -> Result<Option<Mat>, WatchmanError>;

    /// Release underlying resources.
    fn release(&mut self) -> Result<(), WatchmanError>;
}
