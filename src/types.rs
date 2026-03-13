use chrono::{DateTime, Utc};
use serde::Serialize;
use std::path::PathBuf;

#[cfg_attr(not(feature = "vision-opencv"), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LedColor {
    Green,
    Amber,
    Red,
    Off,
    Unknown,
}

impl LedColor {
    pub fn is_nominal(&self) -> bool {
        matches!(self, Self::Green)
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Green => "green",
            Self::Amber => "amber",
            Self::Red => "red",
            Self::Off => "off",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Roi {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Roi {
    pub fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RackProfile {
    pub rack_id: String,
    pub roi: Roi,
    pub blink_history_size: usize,
}

impl RackProfile {
    pub fn new(rack_id: impl Into<String>, roi: Roi) -> Self {
        Self {
            rack_id: rack_id.into(),
            roi,
            blink_history_size: 6,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct DetectionThresholds {
    pub min_area_ratio: f64,
    pub green_hue_range: (u8, u8),
    pub amber_hue_range: (u8, u8),
    pub red_low_hue_range: (u8, u8),
    pub red_high_hue_range: (u8, u8),
    pub min_saturation: u8,
    pub min_value: u8,
}

impl Default for DetectionThresholds {
    fn default() -> Self {
        Self {
            min_area_ratio: 0.015,
            green_hue_range: (35, 90),
            amber_hue_range: (10, 34),
            red_low_hue_range: (0, 10),
            red_high_hue_range: (170, 180),
            min_saturation: 80,
            min_value: 80,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertSeverity {
    Info,
    Warning,
    Critical,
}

#[derive(Debug, Clone, Serialize)]
pub struct FrameContext {
    pub source_name: String,
    pub captured_at: DateTime<Utc>,
    pub frame_index: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DetectionSample {
    pub rack_id: String,
    pub source_name: String,
    pub captured_at: DateTime<Utc>,
    pub frame_index: u64,
    pub color: LedColor,
    pub confidence: f64,
    pub area_ratio: f64,
    pub is_blinking: bool,
    pub roi: Roi,
}

impl DetectionSample {
    pub fn severity(&self) -> AlertSeverity {
        match self.color {
            LedColor::Red => AlertSeverity::Critical,
            LedColor::Amber | LedColor::Off | LedColor::Unknown => AlertSeverity::Warning,
            LedColor::Green => AlertSeverity::Info,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AlertEvent {
    pub rack_id: String,
    pub source_name: String,
    pub detected_at: DateTime<Utc>,
    pub frame_index: u64,
    pub current_color: LedColor,
    pub previous_color: Option<LedColor>,
    pub confidence: f64,
    pub is_blinking: bool,
    pub capture_path: Option<PathBuf>,
    pub severity: AlertSeverity,
    pub message: String,
}

impl AlertEvent {
    pub fn from_sample(sample: &DetectionSample, previous_color: Option<LedColor>) -> Self {
        let message = format!(
            "Rack {} transitioned to {} at {}",
            sample.rack_id,
            sample.color.label(),
            sample.captured_at.to_rfc3339()
        );

        Self {
            rack_id: sample.rack_id.clone(),
            source_name: sample.source_name.clone(),
            detected_at: sample.captured_at,
            frame_index: sample.frame_index,
            current_color: sample.color.clone(),
            previous_color,
            confidence: sample.confidence,
            is_blinking: sample.is_blinking,
            capture_path: None,
            severity: sample.severity(),
            message,
        }
    }
}
