use crate::config::CaptureSource;
use crate::error::{AppError, AppResult};
use crate::types::{DetectionSample, DetectionThresholds, FrameContext, LedColor, RackProfile};
use std::path::{Path, PathBuf};

pub trait VisionDetector {
    fn analyze(
        &mut self,
        frame: &Frame,
        rack: &RackProfile,
        context: &FrameContext,
    ) -> AppResult<DetectionSample>;
}

#[cfg(feature = "vision-opencv")]
pub type Frame = opencv::prelude::Mat;

#[cfg(not(feature = "vision-opencv"))]
#[derive(Debug, Clone, Default)]
pub struct Frame;

#[cfg(feature = "vision-opencv")]
mod imp {
    use super::*;
    use opencv::core::{self, Rect, Scalar, Vector};
    use opencv::imgcodecs;
    use opencv::imgproc;
    use opencv::prelude::*;
    use opencv::videoio;
    use std::collections::{HashMap, VecDeque};

    pub enum FrameSource {
        Camera(videoio::VideoCapture),
        Video(videoio::VideoCapture),
        Image(Frame),
    }

    impl FrameSource {
        pub fn open(source: &CaptureSource) -> AppResult<Self> {
            match source {
                CaptureSource::CameraIndex(index) => {
                    let capture = videoio::VideoCapture::new(*index, videoio::CAP_ANY)?;
                    validate_capture(capture, source)
                }
                CaptureSource::VideoFile(path) => {
                    let path_str = path.to_str().ok_or_else(|| {
                        AppError::Config("video path is not valid UTF-8".to_string())
                    })?;
                    let capture = videoio::VideoCapture::from_file(path_str, videoio::CAP_ANY)?;
                    validate_capture(capture, source)
                }
                CaptureSource::ImageFile(path) => {
                    let path_str = path.to_str().ok_or_else(|| {
                        AppError::Config("image path is not valid UTF-8".to_string())
                    })?;
                    let frame = imgcodecs::imread(path_str, imgcodecs::IMREAD_COLOR)?;
                    if frame.empty() {
                        return Err(AppError::Config(format!(
                            "could not load image source at {}",
                            path.display()
                        )));
                    }
                    Ok(Self::Image(frame))
                }
            }
        }

        pub fn read(&mut self) -> AppResult<Option<Frame>> {
            match self {
                Self::Camera(capture) | Self::Video(capture) => {
                    let mut frame = Frame::default();
                    capture.read(&mut frame)?;
                    if frame.empty() {
                        return Ok(None);
                    }
                    Ok(Some(frame))
                }
                Self::Image(frame) => Ok(Some(frame.clone())),
            }
        }
    }

    fn validate_capture(
        capture: videoio::VideoCapture,
        source: &CaptureSource,
    ) -> AppResult<FrameSource> {
        if !capture.is_opened()? {
            return Err(AppError::Config(format!(
                "unable to open capture source {}",
                source.label()
            )));
        }

        match source {
            CaptureSource::CameraIndex(_) => Ok(FrameSource::Camera(capture)),
            CaptureSource::VideoFile(_) => Ok(FrameSource::Video(capture)),
            CaptureSource::ImageFile(_) => Err(AppError::Config(
                "validate_capture was called for an image source".to_string(),
            )),
        }
    }

    pub struct HsvLedDetector {
        thresholds: DetectionThresholds,
        history: HashMap<String, VecDeque<LedColor>>,
    }

    impl HsvLedDetector {
        pub fn new(thresholds: DetectionThresholds) -> Self {
            Self {
                thresholds,
                history: HashMap::new(),
            }
        }
    }

    impl VisionDetector for HsvLedDetector {
        fn analyze(
            &mut self,
            frame: &Frame,
            rack: &RackProfile,
            context: &FrameContext,
        ) -> AppResult<DetectionSample> {
            let rect = clamp_rect(frame, rack);
            let roi_view = frame.roi(rect)?;
            let mut hsv = Frame::default();
            imgproc::cvt_color(&roi_view, &mut hsv, imgproc::COLOR_BGR2HSV, 0)?;

            let green_ratio = mask_ratio(
                &hsv,
                self.thresholds.green_hue_range,
                self.thresholds.min_saturation,
                self.thresholds.min_value,
            )?;
            let amber_ratio = mask_ratio(
                &hsv,
                self.thresholds.amber_hue_range,
                self.thresholds.min_saturation,
                self.thresholds.min_value,
            )?;
            let red_ratio = red_mask_ratio(
                &hsv,
                self.thresholds.red_low_hue_range,
                self.thresholds.red_high_hue_range,
                self.thresholds.min_saturation,
                self.thresholds.min_value,
            )?;

            let (color, area_ratio) = [
                (LedColor::Green, green_ratio),
                (LedColor::Amber, amber_ratio),
                (LedColor::Red, red_ratio),
            ]
            .into_iter()
            .max_by(|(_, left), (_, right)| left.partial_cmp(right).unwrap())
            .unwrap();

            let color = if area_ratio >= self.thresholds.min_area_ratio {
                color
            } else {
                LedColor::Off
            };

            let is_blinking = update_blink_history(&mut self.history, rack, color.clone());

            Ok(DetectionSample {
                rack_id: rack.rack_id.clone(),
                source_name: context.source_name.clone(),
                captured_at: context.captured_at,
                frame_index: context.frame_index,
                color,
                confidence: area_ratio.clamp(0.0, 1.0),
                area_ratio,
                is_blinking,
                roi: rack.roi.clone(),
            })
        }
    }

    fn clamp_rect(frame: &Frame, rack: &RackProfile) -> Rect {
        let max_x = frame.cols().max(1);
        let max_y = frame.rows().max(1);
        let x = rack.roi.x.clamp(0, max_x - 1);
        let y = rack.roi.y.clamp(0, max_y - 1);
        let width = rack.roi.width.max(1).min(max_x - x);
        let height = rack.roi.height.max(1).min(max_y - y);

        Rect::new(x, y, width, height)
    }

    fn mask_ratio(
        hsv: &Frame,
        hue_range: (u8, u8),
        min_saturation: u8,
        min_value: u8,
    ) -> AppResult<f64> {
        let mut mask = Frame::default();
        core::in_range(
            hsv,
            &Scalar::new(
                f64::from(hue_range.0),
                f64::from(min_saturation),
                f64::from(min_value),
                0.0,
            ),
            &Scalar::new(f64::from(hue_range.1), 255.0, 255.0, 0.0),
            &mut mask,
        )?;

        let total_pixels = f64::from(mask.rows() * mask.cols());
        if total_pixels <= 0.0 {
            return Ok(0.0);
        }

        Ok(f64::from(core::count_non_zero(&mask)?) / total_pixels)
    }

    fn red_mask_ratio(
        hsv: &Frame,
        low_range: (u8, u8),
        high_range: (u8, u8),
        min_saturation: u8,
        min_value: u8,
    ) -> AppResult<f64> {
        let mut low_mask = Frame::default();
        core::in_range(
            hsv,
            &Scalar::new(
                f64::from(low_range.0),
                f64::from(min_saturation),
                f64::from(min_value),
                0.0,
            ),
            &Scalar::new(f64::from(low_range.1), 255.0, 255.0, 0.0),
            &mut low_mask,
        )?;

        let mut high_mask = Frame::default();
        core::in_range(
            hsv,
            &Scalar::new(
                f64::from(high_range.0),
                f64::from(min_saturation),
                f64::from(min_value),
                0.0,
            ),
            &Scalar::new(f64::from(high_range.1), 255.0, 255.0, 0.0),
            &mut high_mask,
        )?;

        let mut red_mask = Frame::default();
        core::bitwise_or(&low_mask, &high_mask, &mut red_mask, &core::no_array())?;
        let total_pixels = f64::from(red_mask.rows() * red_mask.cols());
        if total_pixels <= 0.0 {
            return Ok(0.0);
        }

        Ok(f64::from(core::count_non_zero(&red_mask)?) / total_pixels)
    }

    fn update_blink_history(
        history: &mut HashMap<String, VecDeque<LedColor>>,
        rack: &RackProfile,
        color: LedColor,
    ) -> bool {
        let entry = history
            .entry(rack.rack_id.clone())
            .or_insert_with(|| VecDeque::with_capacity(rack.blink_history_size));

        if entry.len() == rack.blink_history_size {
            entry.pop_front();
        }
        entry.push_back(color.clone());

        let transitions = entry
            .iter()
            .zip(entry.iter().skip(1))
            .filter(|(left, right)| left != right)
            .count();
        let contains_off = entry.iter().any(|sample| matches!(sample, LedColor::Off));
        let contains_color = entry
            .iter()
            .any(|sample| sample == &color && !matches!(sample, LedColor::Off));

        transitions >= 2 && contains_off && contains_color
    }

    pub fn persist_alert_frame(
        frame: &Frame,
        alert_directory: &Path,
        rack_id: &str,
        color: &LedColor,
        detected_at: &chrono::DateTime<chrono::Utc>,
    ) -> AppResult<PathBuf> {
        std::fs::create_dir_all(alert_directory)?;
        let file_name = format!(
            "{}_{}_{}.jpg",
            rack_id,
            detected_at.format("%Y%m%dT%H%M%SZ"),
            color.label()
        );
        let full_path = alert_directory.join(file_name);
        let path_str = full_path
            .to_str()
            .ok_or_else(|| AppError::Config("alert directory is not valid UTF-8".to_string()))?;

        imgcodecs::imwrite(path_str, frame, &Vector::<i32>::new())?;
        Ok(full_path)
    }
}

#[cfg(not(feature = "vision-opencv"))]
mod imp {
    use super::*;

    pub struct FrameSource;

    impl FrameSource {
        pub fn open(_source: &CaptureSource) -> AppResult<Self> {
            Err(AppError::Config(
                "vision-opencv feature is disabled; install OpenCV and run with `--features vision-opencv`"
                    .to_string(),
            ))
        }

        pub fn read(&mut self) -> AppResult<Option<Frame>> {
            Ok(None)
        }
    }

    pub struct HsvLedDetector {
        _thresholds: DetectionThresholds,
    }

    impl HsvLedDetector {
        pub fn new(thresholds: DetectionThresholds) -> Self {
            Self {
                _thresholds: thresholds,
            }
        }
    }

    impl VisionDetector for HsvLedDetector {
        fn analyze(
            &mut self,
            _frame: &Frame,
            rack: &RackProfile,
            context: &FrameContext,
        ) -> AppResult<DetectionSample> {
            Ok(DetectionSample {
                rack_id: rack.rack_id.clone(),
                source_name: context.source_name.clone(),
                captured_at: context.captured_at,
                frame_index: context.frame_index,
                color: LedColor::Unknown,
                confidence: 0.0,
                area_ratio: 0.0,
                is_blinking: false,
                roi: rack.roi.clone(),
            })
        }
    }

    pub fn persist_alert_frame(
        _frame: &Frame,
        _alert_directory: &Path,
        _rack_id: &str,
        _color: &LedColor,
        _detected_at: &chrono::DateTime<chrono::Utc>,
    ) -> AppResult<PathBuf> {
        Err(AppError::Config(
            "persist_alert_frame requires the `vision-opencv` feature".to_string(),
        ))
    }
}

pub use imp::{persist_alert_frame, FrameSource, HsvLedDetector};
