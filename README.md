# YUKAWA-systems

## AADC Watchman Prototype

YUKAWA LLC の "Autonomous AI Data Center" 向けに、監視カメラ映像からラックLED状態を解析し、
異常時に顧客通知とAI音声報告を自動化する Rust プロトタイプです。

### Narrative Flow

監視ループの視線誘導は、次の一本線で設計しています。

1. `FrameSource` がカメラ / 動画 / 画像からフレームを取得
2. `VisionDetector` が ROI を HSV 解析して LED 状態を判定
3. `Watchman` が状態変化と異常をイベント化
4. `NotificationSink` と `VoiceAlertGateway` が非同期通知
5. `EventPublisher` が構造化ログを出力し、将来の WebSocket 配信へ接続

### Proposed Directory Structure

```text
.
├── Cargo.toml
├── README.md
└── src
    ├── config.rs         # 実行設定・環境変数ローダ
    ├── detection.rs      # OpenCVソース取得 / HSV判定 / 異常キャプチャ
    ├── error.rs          # Resultベースの共通エラー
    ├── main.rs           # エントリポイント
    ├── notification.rs   # 顧客通知・音声通知・構造化イベント出力Trait
    ├── types.rs          # ドメインモデル
    └── watchman.rs       # 監視オーケストレーション
```

### Current Capabilities

- OpenCV ベースの `Camera / Video / Image` 入力
- ROI 抽出
- HSV 空間で `green / amber / red` を分類
- `off` を含む簡易点滅判定
- 状態変化または異常時の `AlertEvent` 発火
- 異常フレームの JPG 保存
- 通知系と音声系を Trait で分離
- `tokio::join!` による通知・架電スタブの並列実行
- JSON 構造化ログ出力

### Environment Variables

```bash
# Source selection
export AADC_CAMERA_INDEX=0
# or
export AADC_VIDEO_PATH=/path/to/input.mp4
# or
export AADC_IMAGE_PATH=/path/to/frame.jpg

# Rack metadata
export AADC_RACK_ID=rack-a01
export AADC_RACK_ROI=120,80,80,80

# Loop control
export AADC_POLL_INTERVAL_MS=750
export AADC_MAX_ITERATIONS=20
export AADC_ALERT_DIR=artifacts/alerts

# Notification stubs or real endpoints
export AADC_NOTIFICATION_ENDPOINT=stub://sendgrid
export AADC_NOTIFICATION_RECIPIENTS=ops@example.com,cto@example.com
export AADC_VOICE_ENDPOINT=stub://twilio
export AADC_VOICE_FROM=+815000000000
export AADC_VOICE_TO=+819000000000
```

### Run

```bash
cargo run
```

OpenCV 未導入環境ではデフォルトビルドが通るようにしてあり、実際の視覚処理は feature で有効化します。

```bash
cargo run --features vision-opencv
```

`vision-opencv` を使う場合は OpenCV の system library と `opencv4.pc` が必要です。