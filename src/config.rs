use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::domain::led::LedRoi;
use crate::domain::rack::{CameraSource, Rack};
use crate::surveillance::engine::SurveillanceConfig;

/// Top-level application configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub racks: Vec<RackConfig>,
    pub notification: NotificationConfig,
    pub surveillance: SurveillanceSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RackConfig {
    pub id: String,
    pub location: String,
    pub camera: CameraConfig,
    pub leds: Vec<LedRoiConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum CameraConfig {
    Device(i32),
    Uri(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LedRoiConfig {
    pub label: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationConfig {
    pub sendgrid: Option<SendGridConfig>,
    pub twilio: Option<TwilioConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SendGridConfig {
    pub api_key: String,
    pub from_email: String,
    pub to_emails: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TwilioConfig {
    pub account_sid: String,
    pub auth_token: String,
    pub from_number: String,
    pub to_numbers: Vec<String>,
    pub twiml_base_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SurveillanceSettings {
    pub frame_interval_ms: u64,
    pub capture_dir: String,
    pub alert_threshold: u32,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            racks: vec![RackConfig {
                id: "RACK-001".to_string(),
                location: "DC-Tokyo-A1-Row3".to_string(),
                camera: CameraConfig::Device(0),
                leds: vec![
                    LedRoiConfig {
                        label: "PSU-1".to_string(),
                        x: 100,
                        y: 200,
                        width: 30,
                        height: 30,
                    },
                    LedRoiConfig {
                        label: "PSU-2".to_string(),
                        x: 100,
                        y: 250,
                        width: 30,
                        height: 30,
                    },
                    LedRoiConfig {
                        label: "NIC-1".to_string(),
                        x: 150,
                        y: 200,
                        width: 30,
                        height: 30,
                    },
                ],
            }],
            notification: NotificationConfig {
                sendgrid: None,
                twilio: None,
            },
            surveillance: SurveillanceSettings {
                frame_interval_ms: 500,
                capture_dir: "captures".to_string(),
                alert_threshold: 3,
            },
        }
    }
}

impl RackConfig {
    pub fn to_rack(&self) -> Rack {
        let source = match &self.camera {
            CameraConfig::Device(idx) => CameraSource::Device(*idx),
            CameraConfig::Uri(uri) => CameraSource::Uri(uri.clone()),
        };
        let rois = self
            .leds
            .iter()
            .map(|l| LedRoi::new(&l.label, l.x, l.y, l.width, l.height))
            .collect();
        Rack::new(&self.id, &self.location, source, rois)
    }
}

impl SurveillanceSettings {
    pub fn to_engine_config(&self) -> SurveillanceConfig {
        SurveillanceConfig {
            frame_interval: Duration::from_millis(self.frame_interval_ms),
            capture_dir: self.capture_dir.clone(),
            alert_threshold: self.alert_threshold,
        }
    }
}
