use std::env;

use serde::Serialize;

use crate::error::{Result, WatchmanError};

#[derive(Debug, Clone, Serialize)]
pub enum VideoSource {
    Camera(i32),
    File(String),
}

impl VideoSource {
    pub fn parse(raw: &str) -> Self {
        match raw.parse::<i32>() {
            Ok(index) => Self::Camera(index),
            Err(_) => Self::File(raw.to_owned()),
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::Camera(index) => format!("camera:{index}"),
            Self::File(path) => format!("file:{path}"),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Roi {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Roi {
    pub fn parse(raw: &str) -> Result<Self> {
        let values: Vec<_> = raw.split(',').map(str::trim).collect();
        if values.len() != 4 {
            return Err(WatchmanError::Config(format!(
                "ROI must have 4 comma-separated values, got `{raw}`"
            )));
        }

        let x = values[0]
            .parse::<i32>()
            .map_err(|_| WatchmanError::Config(format!("invalid ROI x value: `{}`", values[0])))?;
        let y = values[1]
            .parse::<i32>()
            .map_err(|_| WatchmanError::Config(format!("invalid ROI y value: `{}`", values[1])))?;
        let width = values[2].parse::<i32>().map_err(|_| {
            WatchmanError::Config(format!("invalid ROI width value: `{}`", values[2]))
        })?;
        let height = values[3].parse::<i32>().map_err(|_| {
            WatchmanError::Config(format!("invalid ROI height value: `{}`", values[3]))
        })?;

        if width <= 0 || height <= 0 {
            return Err(WatchmanError::Config(format!(
                "ROI width/height must be positive, got `{raw}`"
            )));
        }

        Ok(Self {
            x,
            y,
            width,
            height,
        })
    }

    pub fn clamp(&self, frame_width: i32, frame_height: i32) -> Self {
        let x = self.x.clamp(0, frame_width.saturating_sub(1));
        let y = self.y.clamp(0, frame_height.saturating_sub(1));
        let width = self.width.clamp(1, frame_width.saturating_sub(x));
        let height = self.height.clamp(1, frame_height.saturating_sub(y));

        Self {
            x,
            y,
            width,
            height,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct WatchmanConfig {
    pub rack_id: String,
    pub source: VideoSource,
    pub roi: Roi,
    pub poll_interval_ms: u64,
    pub min_color_ratio: f64,
    pub off_value_threshold: f64,
    pub alert_score_threshold: f64,
    pub capture_dir: String,
    pub alert_cooldown_ms: u64,
    pub notification_endpoint: Option<String>,
    pub notification_api_key: Option<String>,
    pub notification_contact: String,
    pub voice_endpoint: Option<String>,
    pub voice_auth_token: Option<String>,
    pub voice_to: String,
    pub voice_from: String,
    pub event_sink_endpoint: Option<String>,
    pub event_sink_api_key: Option<String>,
}

impl WatchmanConfig {
    pub fn from_env() -> Result<Self> {
        let rack_id = env::var("AADC_RACK_ID").unwrap_or_else(|_| "RACK-01".to_owned());
        let source =
            VideoSource::parse(&env::var("AADC_SOURCE").unwrap_or_else(|_| "0".to_owned()));
        let roi = Roi::parse(&env::var("AADC_ROI").unwrap_or_else(|_| "120,120,80,80".to_owned()))?;
        let poll_interval_ms = parse_u64("AADC_INTERVAL_MS", 800)?;
        let min_color_ratio = parse_f64("AADC_MIN_COLOR_RATIO", 0.02)?;
        let off_value_threshold = parse_f64("AADC_OFF_VALUE_THRESHOLD", 40.0)?;
        let alert_score_threshold = parse_f64("AADC_ALERT_SCORE_THRESHOLD", 0.35)?;
        let capture_dir = env::var("AADC_CAPTURE_DIR").unwrap_or_else(|_| "captures".to_owned());
        let alert_cooldown_ms = parse_u64("AADC_ALERT_COOLDOWN_MS", 30_000)?;

        let notification_endpoint = env::var("AADC_NOTIFY_ENDPOINT").ok();
        let notification_api_key = env::var("AADC_NOTIFY_API_KEY").ok();
        let notification_contact =
            env::var("AADC_NOTIFY_CONTACT").unwrap_or_else(|_| "ops@example.com".to_owned());

        let voice_endpoint = env::var("AADC_VOICE_ENDPOINT").ok();
        let voice_auth_token = env::var("AADC_VOICE_AUTH_TOKEN").ok();
        let voice_to = env::var("AADC_VOICE_TO").unwrap_or_else(|_| "+810000000000".to_owned());
        let voice_from = env::var("AADC_VOICE_FROM").unwrap_or_else(|_| "+819999999999".to_owned());
        let event_sink_endpoint = env::var("AADC_EVENT_ENDPOINT").ok();
        let event_sink_api_key = env::var("AADC_EVENT_API_KEY").ok();

        Ok(Self {
            rack_id,
            source,
            roi,
            poll_interval_ms,
            min_color_ratio,
            off_value_threshold,
            alert_score_threshold,
            capture_dir,
            alert_cooldown_ms,
            notification_endpoint,
            notification_api_key,
            notification_contact,
            voice_endpoint,
            voice_auth_token,
            voice_to,
            voice_from,
            event_sink_endpoint,
            event_sink_api_key,
        })
    }

    pub fn source_label(&self) -> String {
        self.source.label()
    }
}

fn parse_u64(name: &str, default: u64) -> Result<u64> {
    match env::var(name) {
        Ok(value) => value.parse::<u64>().map_err(|_| {
            WatchmanError::Config(format!("environment `{name}` must be u64, got `{value}`"))
        }),
        Err(_) => Ok(default),
    }
}

fn parse_f64(name: &str, default: f64) -> Result<f64> {
    match env::var(name) {
        Ok(value) => value.parse::<f64>().map_err(|_| {
            WatchmanError::Config(format!("environment `{name}` must be f64, got `{value}`"))
        }),
        Err(_) => Ok(default),
    }
}
