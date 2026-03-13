//! ビジュアル検知レイヤー
//! カメラ映像からサーバーラックLEDの状態をHSV色空間で解析

#[cfg(feature = "opencv")]
mod opencv_detector;

#[cfg(not(feature = "opencv"))]
mod mock_detector;

#[cfg(feature = "opencv")]
pub use opencv_detector::OpencvLedDetector;

#[cfg(not(feature = "opencv"))]
pub use mock_detector::MockLedDetector as OpencvLedDetector;

use crate::models::DetectionResult;
use anyhow::Result;

/// 検知ロジックのTrait（将来的な拡張・差し替えを考慮）
#[async_trait::async_trait]
pub trait LedDetector: Send + Sync {
    /// フレームから現在のLED状態を検出
    async fn detect_led_state(&self) -> Result<DetectionResult>;

    /// ROI（関心領域）の設定
    fn set_roi(&mut self, x: u32, y: u32, width: u32, height: u32);

    /// ソース（カメラ/画像/動画）の初期化
    async fn initialize(&mut self, source: &str) -> Result<()>;

    /// 現在のフレームを指定パスに保存（対応しない検知器は何もしない）
    fn save_snapshot(&self, _path: &str) -> Result<()> {
        Ok(())
    }
}
