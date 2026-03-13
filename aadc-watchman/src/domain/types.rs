/// AADCの心臓部: ドメイン型定義
/// ナラティブ: 「観測対象の世界」を厳密に型で表現する。
/// 全ての下流モジュールはこの定義に依存する。

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// -----------------------------------------------------------------------------
// LED 状態モデル
// -----------------------------------------------------------------------------

/// サーバーラックのLED発光色。
/// HSV色空間での判別結果をこの列挙型にマッピングする。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LedColor {
    /// 正常稼働 (Green: H=40-80)
    Green,
    /// 要注意/警告 (Amber: H=15-40)
    Amber,
    /// 異常/障害 (Red: H=0-15 or H=160-180)
    Red,
    /// LEDオフまたは検出不能
    Unknown,
}

impl LedColor {
    /// 異常状態であるかを判定する。Greenのみが正常。
    pub fn is_anomalous(&self) -> bool {
        !matches!(self, LedColor::Green)
    }

    /// アラート優先度スコア (0=正常, 100=最高優先度)
    pub fn severity(&self) -> u8 {
        match self {
            LedColor::Green => 0,
            LedColor::Unknown => 10,
            LedColor::Amber => 50,
            LedColor::Red => 100,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            LedColor::Green => "GREEN (正常)",
            LedColor::Amber => "AMBER (警告)",
            LedColor::Red => "RED (異常)",
            LedColor::Unknown => "UNKNOWN (検出不能)",
        }
    }
}

impl std::fmt::Display for LedColor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

// -----------------------------------------------------------------------------
// LED 点灯パターン
// -----------------------------------------------------------------------------

/// 点灯/消灯/点滅の状態。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LedPattern {
    On,
    Off,
    /// 点滅 (Hz単位の周波数を保持)
    Blinking { hz: u8 },
}

// -----------------------------------------------------------------------------
// 関心領域 (ROI: Region of Interest)
// -----------------------------------------------------------------------------

/// カメラフレーム内でLEDを探索する矩形領域。
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Roi {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Roi {
    pub fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self { x, y, width, height }
    }
}

// -----------------------------------------------------------------------------
// ラック定義
// -----------------------------------------------------------------------------

/// 監視対象のサーバーラック設定。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RackConfig {
    /// ユニークなラック識別子 (例: "RACK-A01-U12")
    pub rack_id: String,
    /// 設置場所のラベル
    pub location: String,
    /// このラックのLEDを検索するROI
    pub roi: Roi,
}

impl RackConfig {
    pub fn new(rack_id: impl Into<String>, location: impl Into<String>, roi: Roi) -> Self {
        Self {
            rack_id: rack_id.into(),
            location: location.into(),
            roi,
        }
    }
}

// -----------------------------------------------------------------------------
// 観測結果
// -----------------------------------------------------------------------------

/// 1フレームの検知結果スナップショット。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LedObservation {
    /// 観測対象ラック
    pub rack_id: String,
    /// 検出された色
    pub color: LedColor,
    /// 点灯パターン
    pub pattern: LedPattern,
    /// 観測時刻 (UTC)
    pub observed_at: DateTime<Utc>,
    /// 検出時のHSV平均値 [H, S, V]
    pub hsv_mean: [f32; 3],
    /// 異常キャプチャ画像のパス (異常時のみ)
    pub capture_path: Option<String>,
}

impl LedObservation {
    pub fn new(rack_id: impl Into<String>, color: LedColor, pattern: LedPattern, hsv_mean: [f32; 3]) -> Self {
        Self {
            rack_id: rack_id.into(),
            color,
            pattern,
            observed_at: Utc::now(),
            hsv_mean,
            capture_path: None,
        }
    }
}

// -----------------------------------------------------------------------------
// アラートイベント
// -----------------------------------------------------------------------------

/// 異常検知時に発火されるイベント。通知パイプラインへ流れる中心データ。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlertEvent {
    /// イベントのユニークID
    pub event_id: Uuid,
    /// トリガーとなった観測
    pub observation: LedObservation,
    /// 直前の状態 (状態遷移トリガーの場合)
    pub previous_color: Option<LedColor>,
    /// アラート優先度
    pub severity: u8,
    /// イベント発火時刻
    pub triggered_at: DateTime<Utc>,
}

impl AlertEvent {
    pub fn new(observation: LedObservation, previous_color: Option<LedColor>) -> Self {
        let severity = observation.color.severity();
        Self {
            event_id: Uuid::new_v4(),
            severity,
            previous_color,
            triggered_at: Utc::now(),
            observation,
        }
    }

    /// 通知メッセージ本文を動的生成する。
    pub fn format_message(&self) -> String {
        let prev = self
            .previous_color
            .map(|c| format!(" (前回状態: {})", c))
            .unwrap_or_default();

        format!(
            "[AADC Watchman アラート]\n\
            ラックID  : {rack_id}\n\
            検知時刻  : {time}\n\
            現在状態  : {color}{prev}\n\
            優先度    : {severity}/100\n\
            イベントID: {event_id}",
            rack_id = self.observation.rack_id,
            time = self.observation.observed_at.format("%Y-%m-%d %H:%M:%S UTC"),
            color = self.observation.color,
            prev = prev,
            severity = self.severity,
            event_id = self.event_id,
        )
    }
}

// -----------------------------------------------------------------------------
// 通知結果
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationResult {
    pub channel: String,
    pub success: bool,
    pub message_id: Option<String>,
    pub error: Option<String>,
    pub sent_at: DateTime<Utc>,
}

impl NotificationResult {
    pub fn success(channel: impl Into<String>, message_id: impl Into<String>) -> Self {
        Self {
            channel: channel.into(),
            success: true,
            message_id: Some(message_id.into()),
            error: None,
            sent_at: Utc::now(),
        }
    }

    pub fn failure(channel: impl Into<String>, error: impl Into<String>) -> Self {
        Self {
            channel: channel.into(),
            success: false,
            message_id: None,
            error: Some(error.into()),
            sent_at: Utc::now(),
        }
    }
}
