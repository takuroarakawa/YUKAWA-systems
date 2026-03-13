//! 監視システムのコアデータモデル

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// LED色状態（HSVベースの判別結果）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LedColor {
    /// 正常 (Green)
    #[default]
    Green,
    /// 注意 (Amber)
    Amber,
    /// 異常 (Red)
    Red,
    /// 消灯 / 不明
    Off,
}

impl LedColor {
    pub fn is_healthy(&self) -> bool {
        matches!(self, LedColor::Green)
    }

    /// アラート発火が必要な状態か（Green以外）
    pub fn requires_alert(&self) -> bool {
        matches!(self, LedColor::Amber | LedColor::Red)
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            LedColor::Green => "GREEN",
            LedColor::Amber => "AMBER",
            LedColor::Red => "RED",
            LedColor::Off => "OFF",
        }
    }
}

/// 点滅状態
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlinkState {
    Solid,
    Blinking,
    Unknown,
}

/// 単一LEDの状態
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LedState {
    pub rack_id: String,
    pub position: usize,
    pub color: LedColor,
    pub blink: BlinkState,
    pub confidence: f64,
    pub timestamp: DateTime<Utc>,
}

/// アラートイベント（検知 -> 通知の橋渡し）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlertEvent {
    pub rack_id: String,
    pub detected_at: DateTime<Utc>,
    pub color: LedColor,
    pub message: String,
    pub snapshot_path: Option<String>,
}

impl AlertEvent {
    pub fn new(rack_id: impl Into<String>, color: LedColor, snapshot_path: Option<String>) -> Self {
        let rid = rack_id.into();
        let message = format!(
            "Rack {}: LED status changed to {} at {}",
            rid,
            color.as_str(),
            Utc::now().format("%Y-%m-%d %H:%M:%S UTC")
        );
        Self {
            rack_id: rid,
            detected_at: Utc::now(),
            color,
            message,
            snapshot_path,
        }
    }

    /// 通知メッセージ本文を動的に生成
    pub fn notification_body(&self) -> String {
        format!(
            "[AADC Watchman Alert]\n\
             Rack ID: {}\n\
             Detected At: {}\n\
             Status: {}\n\
             Message: {}",
            self.rack_id,
            self.detected_at.format("%Y-%m-%d %H:%M:%S UTC"),
            self.color.as_str(),
            self.message
        )
    }
}

/// 検知レイヤーからの生の出力（Detector Traitの戻り値）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectionResult {
    pub color: LedColor,
    pub confidence: f64,
    pub blinking: bool,
}

impl Default for DetectionResult {
    fn default() -> Self {
        Self {
            color: LedColor::Off,
            confidence: 0.0,
            blinking: false,
        }
    }
}

impl DetectionResult {
    pub fn to_led_state(self, rack_id: impl Into<String>, position: usize) -> LedState {
        LedState {
            rack_id: rack_id.into(),
            position,
            color: self.color,
            blink: if self.blinking {
                BlinkState::Blinking
            } else {
                BlinkState::Solid
            },
            confidence: self.confidence,
            timestamp: Utc::now(),
        }
    }
}
