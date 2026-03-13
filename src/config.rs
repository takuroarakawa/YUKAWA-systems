use crate::error::{AppError, AppResult};
use crate::types::{DetectionThresholds, RackProfile, Roi};
use serde::Serialize;
use std::env;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureSource {
    CameraIndex(i32),
    VideoFile(PathBuf),
    ImageFile(PathBuf),
}

impl CaptureSource {
    pub fn label(&self) -> String {
        match self {
            Self::CameraIndex(index) => format!("camera:{index}"),
            Self::VideoFile(path) => format!("video:{}", path.display()),
            Self::ImageFile(path) => format!("image:{}", path.display()),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct NotificationConfig {
    pub endpoint: String,
    pub recipients: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct VoiceConfig {
    pub endpoint: String,
    pub from_number: String,
    pub to_number: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppConfig {
    pub capture_source: CaptureSource,
    pub poll_interval_ms: u64,
    pub alert_directory: PathBuf,
    pub rack_profiles: Vec<RackProfile>,
    pub thresholds: DetectionThresholds,
    pub notification: NotificationConfig,
    pub voice: VoiceConfig,
    pub max_iterations: Option<u64>,
}

impl AppConfig {
    pub fn from_env() -> AppResult<Self> {
        let rack_id = env::var("AADC_RACK_ID").unwrap_or_else(|_| "rack-a01".to_string());
        let roi =
            parse_roi(&env::var("AADC_RACK_ROI").unwrap_or_else(|_| "120,80,80,80".to_string()))?;

        let capture_source = match (
            env::var("AADC_IMAGE_PATH").ok(),
            env::var("AADC_VIDEO_PATH").ok(),
            env::var("AADC_CAMERA_INDEX").ok(),
        ) {
            (Some(path), _, _) => CaptureSource::ImageFile(PathBuf::from(path)),
            (_, Some(path), _) => CaptureSource::VideoFile(PathBuf::from(path)),
            (_, _, Some(index)) => CaptureSource::CameraIndex(index.parse().map_err(|error| {
                AppError::Config(format!("AADC_CAMERA_INDEX must be an integer: {error}"))
            })?),
            _ => CaptureSource::CameraIndex(0),
        };

        let poll_interval_ms = env::var("AADC_POLL_INTERVAL_MS")
            .ok()
            .map(|value| {
                value.parse().map_err(|error| {
                    AppError::Config(format!("AADC_POLL_INTERVAL_MS must be a u64: {error}"))
                })
            })
            .transpose()?
            .unwrap_or(750);

        let max_iterations = env::var("AADC_MAX_ITERATIONS")
            .ok()
            .map(|value| {
                value.parse().map_err(|error| {
                    AppError::Config(format!("AADC_MAX_ITERATIONS must be a u64: {error}"))
                })
            })
            .transpose()?;

        Ok(Self {
            capture_source,
            poll_interval_ms,
            alert_directory: env::var("AADC_ALERT_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|_| PathBuf::from("artifacts/alerts")),
            rack_profiles: vec![RackProfile::new(rack_id, roi)],
            thresholds: DetectionThresholds::default(),
            notification: NotificationConfig {
                endpoint: env::var("AADC_NOTIFICATION_ENDPOINT")
                    .unwrap_or_else(|_| "stub://sendgrid".to_string()),
                recipients: env::var("AADC_NOTIFICATION_RECIPIENTS")
                    .unwrap_or_else(|_| "ops@example.com".to_string())
                    .split(',')
                    .map(|entry| entry.trim().to_string())
                    .filter(|entry| !entry.is_empty())
                    .collect(),
            },
            voice: VoiceConfig {
                endpoint: env::var("AADC_VOICE_ENDPOINT")
                    .unwrap_or_else(|_| "stub://twilio".to_string()),
                from_number: env::var("AADC_VOICE_FROM")
                    .unwrap_or_else(|_| "+815000000000".to_string()),
                to_number: env::var("AADC_VOICE_TO")
                    .unwrap_or_else(|_| "+819000000000".to_string()),
            },
            max_iterations,
        })
    }
}

fn parse_roi(value: &str) -> AppResult<Roi> {
    let segments: Vec<&str> = value.split(',').collect();
    if segments.len() != 4 {
        return Err(AppError::Config(
            "AADC_RACK_ROI must have the format x,y,width,height".to_string(),
        ));
    }

    let coords = segments
        .iter()
        .map(|segment| {
            segment.trim().parse::<i32>().map_err(|error| {
                AppError::Config(format!(
                    "AADC_RACK_ROI contains an invalid integer: {error}"
                ))
            })
        })
        .collect::<AppResult<Vec<_>>>()?;

    Ok(Roi::new(coords[0], coords[1], coords[2], coords[3]))
}
