# AADC Watchman — Autonomous AI Data Center Monitor

**YUKAWA LLC** — 次世代無人データセンター向けサーバーラック監視プロトタイプ。

カメラ映像からLED状態（緑・アンバー・赤）をHSV色空間で解析し、異常検知時に自動通知（メール・音声）を実行するバックエンドシステム。

## アーキテクチャ

```
┌─────────────────────────────────────────────────────────────────┐
│                     AADC Watchman                                 │
├──────────────┬──────────────┬──────────────┬─────────────────────┤
│  Detection   │   Alert      │ Notification │      Models         │
│  (OpenCV)    │  Intelligence│ (SendGrid/   │  (LedColor,         │
│  HSV LED解析 │  閾値判定    │  Twilio)     │   AlertEvent)       │
└──────────────┴──────────────┴──────────────┴─────────────────────┘
```

### ディレクトリ構造

```
aadc-watchman/
├── Cargo.toml
├── README.md
└── src/
    ├── main.rs              # メイン監視ループ（Tokio非同期）
    ├── lib.rs               # ライブラリルート
    ├── models/              # データモデル
    │   └── mod.rs           # LedColor, AlertEvent, DetectionResult
    ├── detection/           # 検知レイヤー
    │   ├── mod.rs           # LedDetector trait
    │   ├── opencv_detector.rs  # OpenCV + HSV実装
    │   └── mock_detector.rs    # OpenCV未導入時のモック
    ├── alert/               # アラートインテリジェンス
    │   └── mod.rs           # AlertEngine（閾値判定・スナップショット）
    └── notification/        # 自律通知
        └── mod.rs           # NotificationService（SendGrid/Twilio）
```

## セットアップ

### 前提条件

- Rust 1.70+
- OpenCV 4.x（フル機能利用時。`--no-default-features` でモックモード）

### OpenCV 導入（Ubuntu/Debian）

```bash
sudo apt update
sudo apt install libopencv-dev pkg-config
```

### ビルド

```bash
# OpenCVあり（本番想定）
cargo build --release

# OpenCVなし（開発・CI用モック）
cargo build --no-default-features
```

## 実行

### 環境変数

| 変数 | 説明 |
|------|------|
| `WATCHMAN_SOURCE` | ソース指定。`camera:0` または画像/動画パス |
| `SNAPSHOT_DIR` | 異常検知時のキャプチャ保存先 |
| `ALERT_EMAIL` | 通知先メール（SendGrid設定時） |
| `ALERT_PHONE` | 通知先電話番号（Twilio音声時） |

### 例

```bash
# カメラ監視
WATCHMAN_SOURCE=camera:0 ./target/release/aadc-watchman

# 画像ファイルでテスト
WATCHMAN_SOURCE=/path/to/test.jpg ./target/release/aadc-watchman

# モック（Green常時・ビルド検証用）
cargo run --no-default-features
```

## 技術仕様

- **検知**: OpenCV HSV色空間（緑35-85°, アンバー10-35°, 赤0-10° & 170-180°）
- **非同期**: Tokio（メール・音声を並列実行）
- **通知**: SendGrid（メール）、Twilio（音声・Stub）
- **拡張**: LedDetector / Notifier トレイトで差し替え可能

## License

MIT © YUKAWA LLC
