# YUKAWA-systems

## AADC "The Watchman" Prototype (Rust)

次世代無人データセンター向け監視バックエンドの最小実装です。  
OpenCVでLED状態を判定し、異常時に通知APIと音声架電API(Stub)を非同期で呼び出します。

### Directory Structure

```text
.
├── Cargo.toml
└── src
    ├── main.rs                    # 起動/DI（Detector + Notifier を組み合わせ）
    ├── config.rs                  # 環境変数設定・ROI/動画ソース定義
    ├── error.rs                   # Result / エラー定義
    ├── model.rs                   # DetectionLog / AlertEvent / LED状態モデル
    ├── detector
    │   ├── mod.rs                 # VisualDetector trait
    │   └── opencv_detector.rs     # HSV色判定, 点灯/消灯/点滅推定, キャプチャ保存
    ├── notifier
    │   ├── mod.rs                 # AlertNotifier / VoiceAlerter trait
    │   └── http_clients.rs        # 通知API実装 + Twilio想定Voice Stub
    └── monitor
        ├── mod.rs
        └── watchman.rs            # 非同期監視ループ, イベント判定, 構造化ログ出力
```

### Key Narrative Flow (監視ロジックの流れ)

1. `OpenCvDetector` が映像フレームを取得
2. ROIを切り出し、HSVで `Green / Amber / Red` を比率判定
3. 直近履歴から `On / Off / Blinking` を推定
4. `Watchman` が状態遷移・閾値超過を判定して `AlertEvent` を発火
5. 通知API と 音声API を `tokio::join!` で同時実行
6. 各検知は JSON で構造化ログ出力（将来のWebSocket配信を想定）

### Environment Variables

| Name | Default | Description |
|---|---|---|
| `AADC_RACK_ID` | `RACK-01` | 監視対象ラックID |
| `AADC_SOURCE` | `0` | カメラindex or 画像/動画パス |
| `AADC_ROI` | `120,120,80,80` | ROI (`x,y,width,height`) |
| `AADC_INTERVAL_MS` | `800` | 監視周期(ms) |
| `AADC_MIN_COLOR_RATIO` | `0.02` | 色判定最小比率 |
| `AADC_OFF_VALUE_THRESHOLD` | `40` | 消灯判定用V閾値 |
| `AADC_ALERT_SCORE_THRESHOLD` | `0.35` | 異常スコア閾値 |
| `AADC_CAPTURE_DIR` | `captures` | 異常キャプチャ保存先 |
| `AADC_NOTIFY_ENDPOINT` | none | 通知API endpoint |
| `AADC_NOTIFY_API_KEY` | none | 通知API bearer token |
| `AADC_NOTIFY_CONTACT` | `ops@example.com` | 顧客連絡先 |
| `AADC_VOICE_ENDPOINT` | none | 音声通知API endpoint |
| `AADC_VOICE_AUTH_TOKEN` | none | 音声API bearer token |
| `AADC_VOICE_TO` | `+810000000000` | 着信先 |
| `AADC_VOICE_FROM` | `+819999999999` | 発信元 |

### Run

```bash
cargo run
```