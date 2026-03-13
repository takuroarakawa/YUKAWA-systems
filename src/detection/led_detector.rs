use opencv::core::{self, Mat, Rect, Scalar};
use opencv::imgproc;
use opencv::prelude::*;
use tracing::{debug, instrument};

use crate::domain::led::{HsvRange, LedActivity, LedColor, LedRoi, LedState};
use crate::error::WatchmanError;

use super::traits::LedDetector;

const PIXEL_RATIO_THRESHOLD: f64 = 0.05;

/// HSV-based LED detector that classifies LED color from camera frames.
pub struct HsvLedDetector {
    green_range: HsvRange,
    amber_range: HsvRange,
    red_low_range: HsvRange,
    red_high_range: HsvRange,
    /// Minimum ratio of colored pixels to total ROI pixels to consider the LED "on".
    activation_threshold: f64,
}

impl Default for HsvLedDetector {
    fn default() -> Self {
        Self {
            green_range: HsvRange::green(),
            amber_range: HsvRange::amber(),
            red_low_range: HsvRange::red_low(),
            red_high_range: HsvRange::red_high(),
            activation_threshold: PIXEL_RATIO_THRESHOLD,
        }
    }
}

impl HsvLedDetector {
    pub fn new(activation_threshold: f64) -> Self {
        Self {
            activation_threshold,
            ..Default::default()
        }
    }

    /// Count non-zero pixels in HSV mask for a given range.
    fn count_in_range(hsv_roi: &Mat, range: &HsvRange) -> Result<f64, WatchmanError> {
        let lower = Scalar::new(range.h_min, range.s_min, range.v_min, 0.0);
        let upper = Scalar::new(range.h_max, range.s_max, range.v_max, 0.0);

        let mut mask = Mat::default();
        core::in_range(hsv_roi, &lower, &upper, &mut mask)?;

        let count = core::count_non_zero(&mask)? as f64;
        let total = (hsv_roi.rows() * hsv_roi.cols()) as f64;

        if total == 0.0 {
            return Ok(0.0);
        }

        Ok(count / total)
    }

    /// Classify LED color based on the dominant HSV range match.
    fn classify_color(&self, hsv_roi: &Mat) -> Result<(LedColor, f64), WatchmanError> {
        let green_ratio = Self::count_in_range(hsv_roi, &self.green_range)?;
        let amber_ratio = Self::count_in_range(hsv_roi, &self.amber_range)?;
        let red_low_ratio = Self::count_in_range(hsv_roi, &self.red_low_range)?;
        let red_high_ratio = Self::count_in_range(hsv_roi, &self.red_high_range)?;
        let red_ratio = red_low_ratio + red_high_ratio;

        debug!(
            green = %green_ratio,
            amber = %amber_ratio,
            red = %red_ratio,
            "HSV pixel ratios"
        );

        let candidates = [
            (LedColor::Green, green_ratio),
            (LedColor::Amber, amber_ratio),
            (LedColor::Red, red_ratio),
        ];

        let (color, ratio) = candidates
            .iter()
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
            .copied()
            .unwrap_or((LedColor::Unknown, 0.0));

        if ratio < self.activation_threshold {
            return Ok((LedColor::Unknown, ratio));
        }

        Ok((color, ratio))
    }
}

impl LedDetector for HsvLedDetector {
    #[instrument(skip(self, frame), fields(roi = %roi.label))]
    fn detect(&self, frame: &Mat, roi: &LedRoi) -> Result<LedState, WatchmanError> {
        let frame_rect = Rect::new(0, 0, frame.cols(), frame.rows());
        let roi_rect = Rect::new(roi.x, roi.y, roi.width, roi.height);

        let intersection = frame_rect & roi_rect;
        if intersection.width <= 0 || intersection.height <= 0 {
            return Err(WatchmanError::Detection(format!(
                "ROI '{}' is outside frame bounds",
                roi.label
            )));
        }

        let cropped = Mat::roi(frame, intersection)?;

        let mut hsv = Mat::default();
        imgproc::cvt_color(&cropped, &mut hsv, imgproc::COLOR_BGR2HSV, 0)?;

        let (color, _ratio) = self.classify_color(&hsv)?;

        let activity = if color == LedColor::Unknown {
            LedActivity::Off
        } else {
            LedActivity::On
        };

        Ok(LedState::new(color, activity))
    }
}

/// Detects blinking by comparing consecutive frames and tracking on/off transitions.
pub struct BlinkDetector {
    history_size: usize,
    states: Vec<bool>,
}

impl BlinkDetector {
    pub fn new(history_size: usize) -> Self {
        Self {
            history_size,
            states: Vec::with_capacity(history_size),
        }
    }

    /// Push a new observation (true = LED on, false = LED off).
    /// Returns `LedActivity::Blinking` if alternating pattern detected.
    pub fn observe(&mut self, is_on: bool) -> LedActivity {
        self.states.push(is_on);
        if self.states.len() > self.history_size {
            self.states.remove(0);
        }

        if self.states.len() < 4 {
            return if is_on {
                LedActivity::On
            } else {
                LedActivity::Off
            };
        }

        let transitions: usize = self
            .states
            .windows(2)
            .filter(|w| w[0] != w[1])
            .count();

        let transition_ratio = transitions as f64 / (self.states.len() - 1) as f64;

        if transition_ratio > 0.5 {
            LedActivity::Blinking
        } else if is_on {
            LedActivity::On
        } else {
            LedActivity::Off
        }
    }

    pub fn reset(&mut self) {
        self.states.clear();
    }
}

/// Frame source backed by OpenCV's VideoCapture.
pub struct OpenCvFrameSource {
    capture: opencv::videoio::VideoCapture,
}

impl OpenCvFrameSource {
    pub fn from_device(index: i32) -> Result<Self, WatchmanError> {
        let capture =
            opencv::videoio::VideoCapture::new(index, opencv::videoio::CAP_ANY)?;
        if !capture.is_opened()? {
            return Err(WatchmanError::Detection(format!(
                "Failed to open camera device {}",
                index
            )));
        }
        Ok(Self { capture })
    }

    pub fn from_uri(uri: &str) -> Result<Self, WatchmanError> {
        let capture = opencv::videoio::VideoCapture::from_file(uri, opencv::videoio::CAP_ANY)?;
        if !capture.is_opened()? {
            return Err(WatchmanError::Detection(format!(
                "Failed to open video source: {}",
                uri
            )));
        }
        Ok(Self { capture })
    }
}

impl super::traits::FrameSource for OpenCvFrameSource {
    fn next_frame(&mut self) -> Result<Option<Mat>, WatchmanError> {
        let mut frame = Mat::default();
        let grabbed = self.capture.read(&mut frame)?;

        if !grabbed || frame.empty() {
            return Ok(None);
        }

        Ok(Some(frame))
    }

    fn release(&mut self) -> Result<(), WatchmanError> {
        self.capture.release()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blink_detector_detects_alternating_pattern() {
        let mut bd = BlinkDetector::new(8);
        for &state in &[true, false, true, false, true, false, true, false] {
            bd.observe(state);
        }
        assert_eq!(bd.observe(true), LedActivity::Blinking);
    }

    #[test]
    fn blink_detector_detects_steady_on() {
        let mut bd = BlinkDetector::new(8);
        for _ in 0..8 {
            bd.observe(true);
        }
        assert_eq!(bd.observe(true), LedActivity::On);
    }

    #[test]
    fn led_state_requires_alert_for_non_green() {
        let red = LedState::new(LedColor::Red, LedActivity::On);
        assert!(red.requires_alert());

        let green = LedState::new(LedColor::Green, LedActivity::On);
        assert!(!green.requires_alert());

        let blink = LedState::new(LedColor::Green, LedActivity::Blinking);
        assert!(blink.requires_alert());
    }
}
