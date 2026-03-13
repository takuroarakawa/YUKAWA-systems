use std::{collections::VecDeque, fs, path::PathBuf};

use chrono::Utc;
use opencv::{
    core::{self, Mat, Rect, Scalar, Vector},
    imgcodecs, imgproc,
    prelude::*,
    videoio,
};

use crate::{
    config::{VideoSource, WatchmanConfig},
    detector::VisualDetector,
    error::{Result, WatchmanError},
    model::{FrameDetection, LedColor, LedMode, RackState},
};

const HISTORY_LIMIT: usize = 12;

pub struct OpenCvDetector {
    capture: videoio::VideoCapture,
    source: VideoSource,
    roi: crate::config::Roi,
    min_color_ratio: f64,
    off_value_threshold: f64,
    history: VecDeque<LedColor>,
}

impl OpenCvDetector {
    pub fn new(config: &WatchmanConfig) -> Result<Self> {
        let capture = match &config.source {
            VideoSource::Camera(index) => videoio::VideoCapture::new(*index, videoio::CAP_ANY)?,
            VideoSource::File(path) => videoio::VideoCapture::from_file(path, videoio::CAP_ANY)?,
        };

        if !capture.is_opened()? {
            return Err(WatchmanError::Config(
                "unable to open video source".to_owned(),
            ));
        }

        Ok(Self {
            capture,
            source: config.source.clone(),
            roi: config.roi,
            min_color_ratio: config.min_color_ratio,
            off_value_threshold: config.off_value_threshold,
            history: VecDeque::new(),
        })
    }

    fn read_frame(&mut self) -> Result<Mat> {
        let mut frame = Mat::default();
        self.capture.read(&mut frame)?;

        if frame.empty() && matches!(&self.source, VideoSource::File(_)) {
            self.capture.set(videoio::CAP_PROP_POS_FRAMES, 0.0)?;
            self.capture.read(&mut frame)?;
        }

        if frame.empty() {
            return Err(WatchmanError::Config(
                "video source returned empty frame".to_owned(),
            ));
        }

        Ok(frame)
    }

    fn classify_led_color(&self, green_ratio: f64, amber_ratio: f64, red_ratio: f64) -> LedColor {
        let max_ratio = green_ratio.max(amber_ratio).max(red_ratio);
        if max_ratio < self.min_color_ratio {
            return LedColor::Unknown;
        }

        if red_ratio >= amber_ratio && red_ratio >= green_ratio {
            LedColor::Red
        } else if amber_ratio >= red_ratio && amber_ratio >= green_ratio {
            LedColor::Amber
        } else {
            LedColor::Green
        }
    }

    fn infer_mode(&mut self, current_color: LedColor, mean_v: f64) -> LedMode {
        self.history.push_back(current_color);
        while self.history.len() > HISTORY_LIMIT {
            self.history.pop_front();
        }

        let transitions = self
            .history
            .iter()
            .zip(self.history.iter().skip(1))
            .filter(|(left, right)| left != right)
            .count();
        let unknown_count = self
            .history
            .iter()
            .filter(|color| **color == LedColor::Unknown)
            .count();

        if mean_v < self.off_value_threshold && unknown_count > self.history.len() / 2 {
            LedMode::Off
        } else if transitions >= 4 && unknown_count >= 2 {
            LedMode::Blinking
        } else {
            LedMode::On
        }
    }

    fn roi_rect(&self, frame: &Mat) -> Rect {
        let clamped = self.roi.clamp(frame.cols(), frame.rows());
        Rect::new(clamped.x, clamped.y, clamped.width, clamped.height)
    }
}

impl VisualDetector for OpenCvDetector {
    fn detect(&mut self) -> Result<FrameDetection> {
        let frame = self.read_frame()?;
        let rect = self.roi_rect(&frame);
        let roi = Mat::roi(&frame, rect)?;

        let mut hsv = Mat::default();
        imgproc::cvt_color(&roi, &mut hsv, imgproc::COLOR_BGR2HSV, 0)?;

        let mut green_mask = Mat::default();
        core::in_range(
            &hsv,
            &Scalar::new(35.0, 80.0, 80.0, 0.0),
            &Scalar::new(90.0, 255.0, 255.0, 0.0),
            &mut green_mask,
        )?;

        let mut amber_mask = Mat::default();
        core::in_range(
            &hsv,
            &Scalar::new(10.0, 120.0, 120.0, 0.0),
            &Scalar::new(35.0, 255.0, 255.0, 0.0),
            &mut amber_mask,
        )?;

        let mut red_mask_low = Mat::default();
        core::in_range(
            &hsv,
            &Scalar::new(0.0, 120.0, 120.0, 0.0),
            &Scalar::new(10.0, 255.0, 255.0, 0.0),
            &mut red_mask_low,
        )?;
        let mut red_mask_high = Mat::default();
        core::in_range(
            &hsv,
            &Scalar::new(160.0, 120.0, 120.0, 0.0),
            &Scalar::new(180.0, 255.0, 255.0, 0.0),
            &mut red_mask_high,
        )?;
        let mut red_mask = Mat::default();
        core::bitwise_or(
            &red_mask_low,
            &red_mask_high,
            &mut red_mask,
            &core::no_array(),
        )?;

        let total_pixels = f64::from((rect.width * rect.height).max(1));
        let green_ratio = f64::from(core::count_non_zero(&green_mask)?) / total_pixels;
        let amber_ratio = f64::from(core::count_non_zero(&amber_mask)?) / total_pixels;
        let red_ratio = f64::from(core::count_non_zero(&red_mask)?) / total_pixels;

        let mean = core::mean(&hsv, &core::no_array())?;
        let color = self.classify_led_color(green_ratio, amber_ratio, red_ratio);
        let mode = self.infer_mode(color, mean[2]);

        let mut anomaly_score = amber_ratio.max(red_ratio);
        if mode != LedMode::On {
            anomaly_score = anomaly_score.max(0.5);
        }

        Ok(FrameDetection {
            timestamp: Utc::now(),
            rack_state: RackState {
                color,
                mode,
                green_ratio,
                amber_ratio,
                red_ratio,
                anomaly_score,
            },
            frame,
        })
    }

    fn save_anomaly_frame(
        &self,
        frame: &Mat,
        rack_id: &str,
        timestamp: chrono::DateTime<chrono::Utc>,
        capture_dir: &str,
    ) -> Result<String> {
        fs::create_dir_all(capture_dir)?;
        let filename = format!(
            "{}_{}_anomaly.jpg",
            rack_id,
            timestamp.format("%Y%m%dT%H%M%S%.3fZ")
        );
        let output_path = PathBuf::from(capture_dir).join(filename);
        let path_text = output_path.to_string_lossy().to_string();
        let params = Vector::<i32>::new();
        let success = imgcodecs::imwrite(&path_text, frame, &params)?;
        if !success {
            return Err(WatchmanError::Config(format!(
                "failed to save anomaly frame to `{path_text}`"
            )));
        }
        Ok(path_text)
    }
}
