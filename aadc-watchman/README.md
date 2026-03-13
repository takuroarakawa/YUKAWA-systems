# AADC Watchman

**Autonomous AI Data Center — The Watchman**
YUKAWA LLC が開発する次世代無人データセンター監視バックエンド。

> 人間オペレーターによる「目視巡回」と「伝言ゲーム」を完全に自動化する。

---

## アーキテクチャ

```
カメラ映像
    │
    ▼
┌──────────────────────┐
│   Vision Layer       │  OpenCV / Simulator
│   LED色をHSVで識別   │  Green / Amber / Red
└──────────┬───────────┘
           │ LedObservation
           ▼
┌──────────────────────┐
│   Alert Engine       │  状態遷移検知
│   連続異常判定       │  誤検知フィルタリング
└──────────┬───────────┘
           │ AlertEvent (mpsc Channel)
           ▼
┌──────────────────────┐
│   Notification       │  非同期並列送信
│   Dispatcher         ├─► Email (SendGrid)
│                      └─► Voice (Twilio AI音声)
└──────────────────────┘
```

### モジュール構成

```
src/
├── main.rs                  # エントリーポイント・監視ループ・設定
├── domain/
│   ├── types.rs             # LedColor, AlertEvent, RackConfig 等の型定義
│   └── traits.rs            # LedDetector, Notifier, DashboardBroadcaster Trait
├── vision/
│   ├── simulator.rs         # シミュレーター検知器 (常にビルド可能)
│   └── opencv_detector.rs   # OpenCV実装 (--features vision で有効化)
├── alert/
│   └── engine.rs            # アラート判定エンジン
└── notification/
    ├── email.rs             # SendGrid メール通知
    ├── voice.rs             # Twilio AI音声通話
    └── mod.rs               # NotificationDispatcher
```

---

## セットアップ

### 前提条件

- Rust 1.75+
- (オプション) OpenCV 4.x (`--features vision` 使用時)

### 基本セットアップ

```bash
git clone <repo>
cd aadc-watchman

# 設定ファイルを作成
cp .env.example .env
# .env を編集して API キーを設定

# シミュレーターモードでビルド & 実行
cargo run
```

### OpenCVモード (リアルカメラ)

```bash
# Ubuntu/Debian
sudo apt-get install libopencv-dev

# ビルド & 実行
cargo run --features vision

# カメラソースを環境変数で指定
CAMERA_SOURCE=rtsp://192.168.1.100/stream cargo run --features vision
```

---

## 設定

`.env` ファイルで全設定を管理します。詳細は `.env.example` を参照。

| 環境変数 | デフォルト | 説明 |
|---------|-----------|------|
| `POLL_INTERVAL_MS` | `1000` | フレーム解析間隔 (ms) |
| `ALERT_CONSECUTIVE_THRESHOLD` | `2` | 連続異常検知でアラート発火するまでの回数 |
| `ANOMALY_PROBABILITY` | `0.1` | シミュレーター異常発生率 |
| `SENDGRID_API_KEY` | - | SendGrid APIキー |
| `TWILIO_ACCOUNT_SID` | - | Twilio Account SID |
| `JSON_LOG` | - | `1` に設定するとJSON形式でログ出力 |

---

## LED色判定 (HSV閾値)

| 状態 | 色 | H範囲 | S最小値 | V最小値 |
|------|---|-------|--------|--------|
| 正常 | Green | 35-85 | 80 | 60 |
| 警告 | Amber | 10-35 | 100 | 60 |
| 異常 | Red | 0-10 or 160-179 | 100 | 60 |
| 不明 | - | - | <50 | <30 |

---

## Flutter Dashboard連携 (将来実装)

`JSON_LOG=1` を設定すると全ての観測データ・アラートが JSON 形式で出力されます。
`DashboardBroadcaster` Trait を実装した WebSocket サーバーを追加することで、
Flutter 製のリアルタイムダッシュボードへデータをストリーミングできます。

---

## ライセンス

MIT — YUKAWA LLC
