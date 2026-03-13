//! モック検知器（OpenCV未導入環境向け）
//! 開発・CI用。常にGreenを返し、ビルド検証を可能にする。

use anyhow::Result;

use crate::models::{DetectionResult, LedColor};

/// OpenCVなしで動作するモック検知器
#[derive(Debug, Default)]
pub struct MockLedDetector {
    /// シミュレートする色（テスト用に変更可能）
    pub simulated_color: LedColor,
}

impl MockLedDetector {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait::async_trait]
impl crate::detection::LedDetector for MockLedDetector {
    async fn detect_led_state(&self) -> Result<DetectionResult> {
        Ok(DetectionResult {
            color: self.simulated_color,
            confidence: 0.9,
            blinking: false,
        })
    }

    fn set_roi(&mut self, _x: u32, _y: u32, _width: u32, _height: u32) {
        // モックでは無視
    }

    async fn initialize(&mut self, _source: &str) -> Result<()> {
        Ok(())
    }

    fn save_snapshot(&self, _path: &str) -> Result<()> {
        Ok(())
    }
}
