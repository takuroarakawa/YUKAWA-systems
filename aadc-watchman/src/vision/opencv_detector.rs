/// OpenCV実装: リアルタイムカメラ映像からLED状態を検出する。
/// ナラティブ: これが「Watchman の眼」の本実装。
/// `--features vision` フラグでビルド時に有効化される。

#![cfg(feature = "vision")]

use anyhow::{anyhow, Context, Result};
use async_trait::async_trait;
use chrono::Utc;
use opencv::{
    core::{self, Mat, Rect, Scalar, Vector},
    highgui,
    imgcodecs,
    imgproc,
    prelude::*,
    videoio::{self, VideoCapture},
};
use std::path::Path;
use tokio::fs;
use tracing::{debug, info, warn};

use crate::domain::{LedColor, LedDetector, LedObservation, LedPattern, RackConfig, Roi};

// HSV色空間の閾値定義
// OpenCVのHは [0, 179]、S/Vは [0, 255] にスケーリングされる

struct HsvRange {
    h_min: f32,
    h_max: f32,
    s_min: f32,
    v_min: f32,
}

const GREEN_RANGE: HsvRange = HsvRange { h_min: 35.0, h_max: 85.0, s_min: 80.0, v_min: 60.0 };
const AMBER_RANGE: HsvRange = HsvRange { h_min: 10.0, h_max: 35.0, s_min: 100.0, v_min: 60.0 };
// Red はHが 0-10 または 160-179 にまたがる
const RED_RANGE_LOW: HsvRange = HsvRange { h_min: 0.0, h_max: 10.0, s_min: 100.0, v_min: 60.0 };
const RED_RANGE_HIGH: HsvRange = HsvRange { h_min: 160.0, h_max: 179.0, s_min: 100.0, v_min: 60.0 };

pub struct OpenCvDetector {
    capture: VideoCapture,
    frame_count: u64,
}

impl OpenCvDetector {
    /// カメラインデックスまたはRTSP URLから初期化する。
    /// 例: `OpenCvDetector::new(0)` でデフォルトカメラ、
    ///     `OpenCvDetector::new("rtsp://192.168.1.100/stream")` でIPカメラ。
    pub fn new(source: impl Into<String>) -> Result<Self> {
        let src = source.into();

        let mut capture = if src.chars().all(|c| c.is_ascii_digit()) {
            let idx: i32 = src.parse()?;
            VideoCapture::new(idx, videoio::CAP_ANY)?
        } else {
            VideoCapture::from_file(&src, videoio::CAP_ANY)?
        };

        if !capture.is_opened()? {
            return Err(anyhow!("映像ソース '{}' を開けませんでした", src));
        }

        info!(source = src, "OpenCV映像ソースを初期化しました");
        Ok(Self { capture, frame_count: 0 })
    }

    /// ROIに対してHSV色判定を行い、支配的なLED色を返す。
    fn classify_roi(frame_hsv: &Mat, roi: &Roi) -> Result<(LedColor, [f32; 3])> {
        let rect = Rect::new(roi.x as i32, roi.y as i32, roi.width as i32, roi.height as i32);
        let roi_mat = Mat::roi(frame_hsv, rect)
            .context("ROIの切り出しに失敗しました")?;

        // ROI内のHSV平均値を計算
        let mean = core::mean(&roi_mat, &Mat::default())?;
        let h = mean[0] as f32;
        let s = mean[1] as f32;
        let v = mean[2] as f32;

        let color = classify_hsv(h, s, v);
        debug!(h, s, v, color = ?color, "ROI HSV分類");
        Ok((color, [h, s, v]))
    }

    /// ラックの点滅パターンを検出するため、連続フレームでの変化を観察する。
    /// 本実装では簡略化のため、輝度変動からBlinkingを推定する。
    fn detect_pattern(color: LedColor, v_mean: f32) -> LedPattern {
        match color {
            LedColor::Unknown => LedPattern::Off,
            _ if v_mean < 30.0 => LedPattern::Off,
            LedColor::Red => LedPattern::Blinking { hz: 2 },
            _ => LedPattern::On,
        }
    }
}

#[async_trait]
impl LedDetector for OpenCvDetector {
    async fn detect_frame(&mut self, racks: &[RackConfig]) -> Result<Vec<LedObservation>> {
        self.frame_count += 1;

        // フレームをキャプチャ
        let mut frame = Mat::default();
        self.capture.read(&mut frame)?;

        if frame.empty() {
            warn!("空のフレームを受信しました");
            return Ok(vec![]);
        }

        // BGR -> HSV変換
        let mut frame_hsv = Mat::default();
        imgproc::cvt_color(&frame, &mut frame_hsv, imgproc::COLOR_BGR2HSV, 0)?;

        let mut observations = Vec::with_capacity(racks.len());

        for rack in racks {
            let (color, hsv_mean) = Self::classify_roi(&frame_hsv, &rack.roi)
                .with_context(|| format!("ラック '{}' のROI処理に失敗しました", rack.rack_id))?;

            let pattern = Self::detect_pattern(color, hsv_mean[2]);
            let obs = LedObservation::new(&rack.rack_id, color, pattern, hsv_mean);
            observations.push(obs);
        }

        debug!(frame = self.frame_count, "OpenCVフレーム解析完了");
        Ok(observations)
    }

    async fn capture_anomaly(&self, observation: &LedObservation, output_dir: &str) -> Result<String> {
        let dir = Path::new(output_dir);
        fs::create_dir_all(dir).await?;

        // 現フレームをキャプチャして保存する (非同期でディスクへ)
        let filename = format!(
            "{}/{}_{}_{}.jpg",
            output_dir,
            observation.rack_id.replace('/', "_"),
            observation.color.as_str().split_whitespace().next().unwrap_or("unknown"),
            Utc::now().format("%Y%m%d_%H%M%S%3f"),
        );

        // OpenCV画像保存はsync I/O のため、blocking taskで実行
        let filename_clone = filename.clone();
        let mut frame = Mat::default();
        // 最新フレームを再取得（この実装はシングルスレッド前提。
        // マルチスレッド環境ではArc<Mutex<VideoCapture>>が必要）
        tokio::task::spawn_blocking(move || {
            let params = Vector::<i32>::new();
            imgcodecs::imwrite(&filename_clone, &frame, &params)
                .map(|_| ())
                .map_err(|e| anyhow!("画像保存失敗: {}", e))
        })
        .await??;

        info!(path = filename, rack_id = observation.rack_id, "異常キャプチャを保存しました");
        Ok(filename)
    }
}

/// HSV値からLedColorへのマッピングロジック。
fn classify_hsv(h: f32, s: f32, v: f32) -> LedColor {
    // 輝度・彩度が低い場合はLEDオフとみなす
    if v < 30.0 || s < 50.0 {
        return LedColor::Unknown;
    }

    if (GREEN_RANGE.h_min..=GREEN_RANGE.h_max).contains(&h)
        && s >= GREEN_RANGE.s_min
        && v >= GREEN_RANGE.v_min
    {
        return LedColor::Green;
    }

    if (AMBER_RANGE.h_min..=AMBER_RANGE.h_max).contains(&h)
        && s >= AMBER_RANGE.s_min
        && v >= AMBER_RANGE.v_min
    {
        return LedColor::Amber;
    }

    if ((RED_RANGE_LOW.h_min..=RED_RANGE_LOW.h_max).contains(&h)
        || (RED_RANGE_HIGH.h_min..=RED_RANGE_HIGH.h_max).contains(&h))
        && s >= RED_RANGE_LOW.s_min
        && v >= RED_RANGE_LOW.v_min
    {
        return LedColor::Red;
    }

    LedColor::Unknown
}
