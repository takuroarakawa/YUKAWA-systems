//! OpenCV + HSV色空間によるLED状態検出
//! Green(正常) / Amber(注意) / Red(異常) を識別

use anyhow::{Context, Result};
use opencv::{
    core::{Mat, Rect},
    imgproc,
    prelude::*,
    videoio,
};

use crate::models::{DetectionResult, LedColor};

/// OpenCVベースのLED検出器
pub struct OpencvLedDetector {
    /// ビデオキャプチャまたは画像ソース
    capture: Option<videoio::VideoCapture>,
    /// 関心領域 (x, y, width, height)
    roi: Option<Rect>,
    /// 画像パス（カメラの代わりに静的な画像を使う場合）
    image_path: Option<String>,
}

// HSV色範囲の定義（OpenCV: H 0-180, S/V 0-255）
// Green: 緑色 LED
const HSV_GREEN_LOW: (f64, f64, f64) = (35.0, 50.0, 50.0);
const HSV_GREEN_HIGH: (f64, f64, f64) = (85.0, 255.0, 255.0);

// Amber: アンバー/オレンジ LED
const HSV_AMBER_LOW: (f64, f64, f64) = (10.0, 100.0, 100.0);
const HSV_AMBER_HIGH: (f64, f64, f64) = (35.0, 255.0, 255.0);

// Red: 赤色 LED（赤はHSVで0度と180度付近に跨る）
const HSV_RED_LOW_1: (f64, f64, f64) = (0.0, 100.0, 100.0);
const HSV_RED_HIGH_1: (f64, f64, f64) = (10.0, 255.0, 255.0);
const HSV_RED_LOW_2: (f64, f64, f64) = (170.0, 100.0, 100.0);
const HSV_RED_HIGH_2: (f64, f64, f64) = (180.0, 255.0, 255.0);

impl OpencvLedDetector {
    pub fn new() -> Self {
        Self {
            capture: None,
            roi: None,
            image_path: None,
        }
    }

    /// カメラデバイスで初期化（デバイス番号0 = デフォルトカメラ）
    pub fn with_camera(mut self, device_id: i32) -> Result<Self> {
        let capture = videoio::VideoCapture::new(device_id, videoio::CAP_ANY)
            .context("Failed to open camera")?;

        if !capture.is_opened()? {
            anyhow::bail!("Camera failed to open");
        }

        self.capture = Some(capture);
        Ok(self)
    }

    /// ビデオファイルまたは画像パスで初期化
    pub fn with_source(mut self, path: &str) -> Result<Self> {
        if path.ends_with(".jpg") || path.ends_with(".jpeg") || path.ends_with(".png") {
            self.image_path = Some(path.to_string());
        } else {
            let capture = videoio::VideoCapture::from_file(path, videoio::CAP_ANY)
                .context("Failed to open video/image source")?;

            if !capture.is_opened()? {
                anyhow::bail!("Video/image source failed to open");
            }

            self.capture = Some(capture);
        }
        Ok(self)
    }

    /// ROIを設定
    pub fn set_roi_rect(&mut self, x: i32, y: i32, width: i32, height: i32) {
        self.roi = Some(Rect::new(x, y, width, height));
    }

    /// フレームを取得してLED状態を解析
    fn analyze_frame(&self, frame: &Mat) -> Result<DetectionResult> {
        let working = if let Some(roi) = self.roi {
            opencv::core::Mat::roi(frame, roi)?
        } else {
            frame.clone()
        };

        let hsv = Self::bgr_to_hsv(&working)?;
        let (green_pixels, amber_pixels, red_pixels) = Self::count_colored_pixels(&hsv)?;

        let total = (green_pixels + amber_pixels + red_pixels) as f64;
        let color = if total > 0.0 {
            let g_ratio = green_pixels as f64 / total;
            let a_ratio = amber_pixels as f64 / total;
            let r_ratio = red_pixels as f64 / total;

            if r_ratio > 0.3 {
                LedColor::Red
            } else if a_ratio > 0.3 {
                LedColor::Amber
            } else if g_ratio > 0.2 {
                LedColor::Green
            } else if amber_pixels > green_pixels && amber_pixels > red_pixels {
                LedColor::Amber
            } else if red_pixels > green_pixels && red_pixels > amber_pixels {
                LedColor::Red
            } else if green_pixels > 0 {
                LedColor::Green
            } else {
                LedColor::Off
            }
        } else {
            LedColor::Off
        };

        let blinking = Self::detect_blinking(&working)?;
        let area = (working.rows() * working.cols()).max(1) as f64;
        let confidence = if total > 0.0 {
            (total / area).min(1.0)
        } else {
            0.0
        };

        Ok(DetectionResult {
            color,
            confidence,
            blinking,
        })
    }

    fn bgr_to_hsv(bgr: &Mat) -> Result<Mat> {
        let mut hsv = Mat::default();
        imgproc::cvt_color(bgr, &mut hsv, imgproc::COLOR_BGR2HSV, 0)?;
        Ok(hsv)
    }

    fn count_colored_pixels(hsv: &Mat) -> Result<(u32, u32, u32)> {
        let mut green_mask = Mat::default();
        let mut amber_mask = Mat::default();
        let mut red_mask1 = Mat::default();
        let mut red_mask2 = Mat::default();

        let green_low = opencv::core::Scalar::new(HSV_GREEN_LOW.0, HSV_GREEN_LOW.1, HSV_GREEN_LOW.2, 0.0);
        let green_high = opencv::core::Scalar::new(HSV_GREEN_HIGH.0, HSV_GREEN_HIGH.1, HSV_GREEN_HIGH.2, 255.0);

        let amber_low = opencv::core::Scalar::new(HSV_AMBER_LOW.0, HSV_AMBER_LOW.1, HSV_AMBER_LOW.2, 0.0);
        let amber_high = opencv::core::Scalar::new(HSV_AMBER_HIGH.0, HSV_AMBER_HIGH.1, HSV_AMBER_HIGH.2, 255.0);

        let red_low1 = opencv::core::Scalar::new(HSV_RED_LOW_1.0, HSV_RED_LOW_1.1, HSV_RED_LOW_1.2, 0.0);
        let red_high1 = opencv::core::Scalar::new(HSV_RED_HIGH_1.0, HSV_RED_HIGH_1.1, HSV_RED_HIGH_1.2, 255.0);
        let red_low2 = opencv::core::Scalar::new(HSV_RED_LOW_2.0, HSV_RED_LOW_2.1, HSV_RED_LOW_2.2, 0.0);
        let red_high2 = opencv::core::Scalar::new(HSV_RED_HIGH_2.0, HSV_RED_HIGH_2.1, HSV_RED_HIGH_2.2, 255.0);

        opencv::core::in_range(hsv, &green_low, &green_high, &mut green_mask)?;
        opencv::core::in_range(hsv, &amber_low, &amber_high, &mut amber_mask)?;
        opencv::core::in_range(hsv, &red_low1, &red_high1, &mut red_mask1)?;
        opencv::core::in_range(hsv, &red_low2, &red_high2, &mut red_mask2)?;

        let mut red_mask = Mat::default();
        opencv::core::bitwise_or(&red_mask1, &red_mask2, &mut red_mask)?;

        let green_pixels = opencv::core::count_non_zero(&green_mask)? as u32;
        let amber_pixels = opencv::core::count_non_zero(&amber_mask)? as u32;
        let red_pixels = opencv::core::count_non_zero(&red_mask)? as u32;

        Ok((green_pixels, amber_pixels, red_pixels))
    }

    fn detect_blinking(_frame: &Mat) -> Result<bool> {
        // 点滅検出: 連続フレーム間の輝度変動を監視する拡張ポイント
        // 現在はスケルトンとしてfalseを返す
        Ok(false)
    }

    /// 現在のフレームを指定パスに保存（異常検知時のキャプチャ用）
    pub fn save_snapshot(&self, path: &str) -> Result<()> {
        let frame = self
            .read_frame()?
            .context("No frame available for snapshot")?;
        opencv::imgcodecs::imwrite(path, &frame, &opencv::core::Vector::new())
            .context("Failed to write snapshot")?;
        Ok(())
    }

    /// フレームを取得（カメラ/動画から）
    fn read_frame(&self) -> Result<Option<Mat>> {
        if let Some(ref capture) = self.capture {
            let mut frame = Mat::default();
            capture.read(&mut frame)?;
            if frame.empty()? {
                return Ok(None);
            }
            Ok(Some(frame))
        } else if let Some(ref path) = self.image_path {
            let frame = opencv::imgcodecs::imread(path, opencv::imgcodecs::IMREAD_COLOR)?;
            if frame.empty()? {
                return Ok(None);
            }
            Ok(Some(frame))
        } else {
            Ok(None)
        }
    }
}

#[async_trait::async_trait]
impl crate::detection::LedDetector for OpencvLedDetector {
    async fn detect_led_state(&self) -> Result<DetectionResult> {
        let frame = self
            .read_frame()?
            .context("No frame available from source")?;

        match frame {
            Some(f) => self.analyze_frame(&f),
            None => Ok(DetectionResult {
                color: LedColor::Off,
                confidence: 0.0,
                blinking: false,
            }),
        }
    }

    fn set_roi(&mut self, x: u32, y: u32, width: u32, height: u32) {
        self.set_roi_rect(x as i32, y as i32, width as i32, height as i32);
    }

    async fn initialize(&mut self, source: &str) -> Result<()> {
        let roi = self.roi;
        if source.starts_with("camera:") {
            let device_id: i32 = source
                .strip_prefix("camera:")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            let mut new_self = Self::new().with_camera(device_id)?;
            if let Some(r) = roi {
                new_self.set_roi_rect(r.x, r.y, r.width, r.height);
            }
            *self = new_self;
        } else {
            *self = std::mem::take(self).with_source(source)?;
            if let Some(r) = roi {
                self.set_roi_rect(r.x, r.y, r.width, r.height);
            }
        }
        Ok(())
    }

    fn save_snapshot(&self, path: &str) -> Result<()> {
        let frame = self
            .read_frame()?
            .context("No frame available for snapshot")?;
        opencv::imgcodecs::imwrite(path, &frame, &opencv::core::Vector::new())?;
        Ok(())
    }
}

impl Default for OpencvLedDetector {
    fn default() -> Self {
        Self::new()
    }
}
</think>
修正中: `initialize` の実装と、`OpencvLedDetector` の Clone 問題を解消します。
<｜tool▁calls▁begin｜><｜tool▁call▁begin｜>
StrReplace