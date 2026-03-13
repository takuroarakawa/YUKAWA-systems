use serde::{Deserialize, Serialize};
use std::fmt;

/// LED color classification derived from HSV analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LedColor {
    Green,
    Amber,
    Red,
    Unknown,
}

impl fmt::Display for LedColor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LedColor::Green => write!(f, "GREEN"),
            LedColor::Amber => write!(f, "AMBER"),
            LedColor::Red => write!(f, "RED"),
            LedColor::Unknown => write!(f, "UNKNOWN"),
        }
    }
}

impl LedColor {
    /// Whether this color represents a normal (healthy) state.
    pub fn is_healthy(&self) -> bool {
        matches!(self, LedColor::Green)
    }
}

/// LED activity pattern detected via temporal analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LedActivity {
    On,
    Off,
    Blinking,
}

impl fmt::Display for LedActivity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LedActivity::On => write!(f, "ON"),
            LedActivity::Off => write!(f, "OFF"),
            LedActivity::Blinking => write!(f, "BLINKING"),
        }
    }
}

/// Full LED state: color + activity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LedState {
    pub color: LedColor,
    pub activity: LedActivity,
}

impl LedState {
    pub fn new(color: LedColor, activity: LedActivity) -> Self {
        Self { color, activity }
    }

    pub fn requires_alert(&self) -> bool {
        !self.color.is_healthy() || self.activity == LedActivity::Blinking
    }
}

impl fmt::Display for LedState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.color, self.activity)
    }
}

/// Region of Interest within a camera frame, targeting a single LED indicator.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LedRoi {
    pub label: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl LedRoi {
    pub fn new(label: impl Into<String>, x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            label: label.into(),
            x,
            y,
            width,
            height,
        }
    }
}

/// HSV threshold ranges for each LED color.
/// OpenCV uses H: 0-179, S: 0-255, V: 0-255.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HsvRange {
    pub h_min: f64,
    pub h_max: f64,
    pub s_min: f64,
    pub s_max: f64,
    pub v_min: f64,
    pub v_max: f64,
}

impl HsvRange {
    pub fn green() -> Self {
        Self {
            h_min: 35.0,
            h_max: 85.0,
            s_min: 80.0,
            s_max: 255.0,
            v_min: 80.0,
            v_max: 255.0,
        }
    }

    pub fn amber() -> Self {
        Self {
            h_min: 15.0,
            h_max: 35.0,
            s_min: 80.0,
            s_max: 255.0,
            v_min: 80.0,
            v_max: 255.0,
        }
    }

    pub fn red_low() -> Self {
        Self {
            h_min: 0.0,
            h_max: 15.0,
            s_min: 80.0,
            s_max: 255.0,
            v_min: 80.0,
            v_max: 255.0,
        }
    }

    pub fn red_high() -> Self {
        Self {
            h_min: 165.0,
            h_max: 179.0,
            s_min: 80.0,
            s_max: 255.0,
            v_min: 80.0,
            v_max: 255.0,
        }
    }
}
