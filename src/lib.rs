//! # AADC Watchman - Autonomous AI Data Center Monitor
//!
//! 次世代無人データセンター向けのサーバーラック監視プロトタイプ。
//! カメラ映像からLED状態を解析し、異常検知時に自動通知する。

pub mod alert;
pub mod detection;
pub mod models;
pub mod notification;

pub use alert::AlertEngine;
pub use detection::LedDetector;
pub use models::DetectionResult;
pub use models::*;
pub use notification::NotificationService;
