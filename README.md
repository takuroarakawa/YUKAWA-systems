# AADC Watchman — Autonomous Server Rack Surveillance

**YUKAWA LLC** — Next-generation unmanned data center infrastructure.

## Overview

The Watchman is the visual intelligence core of the Autonomous AI Data Center (AADC).
It continuously monitors server rack LED indicators via camera feeds, detects anomalies through HSV color-space analysis, and autonomously dispatches alerts to operators via email and voice call — eliminating the need for human surveillance.

## Architecture

```
┌─────────────────────────────────────────────────────────┐
│                   Surveillance Engine                    │
│                                                         │
│  ┌──────────────┐   ┌──────────────┐   ┌────────────┐  │
│  │ Frame Source  │──▶│ LED Detector │──▶│   Alert    │  │
│  │  (OpenCV)    │   │   (HSV)      │   │ Intelligence│  │
│  └──────────────┘   └──────────────┘   └─────┬──────┘  │
│                                              │          │
│                    ┌─────────────────────────┘          │
│                    ▼                                    │
│  ┌──────────────────────────────────────────────────┐   │
│  │           Notification Dispatcher (async)         │   │
│  │  ┌──────────────┐  ┌───────────────────────────┐ │   │
│  │  │   SendGrid   │  │   Twilio Voice (AI call)  │ │   │
│  │  │   Email      │  │                           │ │   │
│  │  └──────────────┘  └───────────────────────────┘ │   │
│  └──────────────────────────────────────────────────┘   │
└─────────────────────────────────────────────────────────┘
```

## Project Structure

```
src/
├── main.rs                     # Entry point & async orchestrator
├── config.rs                   # Configuration models (JSON-serializable)
├── error.rs                    # Unified error types (thiserror)
├── domain/
│   ├── led.rs                  # LED color, activity, ROI, HSV ranges
│   ├── rack.rs                 # Rack, camera source, snapshot models
│   └── alert.rs                # Alert events with severity classification
├── detection/
│   ├── traits.rs               # LedDetector & FrameSource traits
│   ├── led_detector.rs         # HSV-based LED classification + blink detection
│   └── capture.rs              # Anomaly frame capture to disk
├── notification/
│   ├── traits.rs               # Notifier async trait
│   ├── email.rs                # SendGrid v3 API integration
│   └── voice.rs                # Twilio voice call integration
└── surveillance/
    └── engine.rs               # Core surveillance loop with debouncing
```

## Tech Stack

| Component | Technology |
|-----------|-----------|
| Language | Rust |
| Vision | OpenCV 4.x (HSV color-space analysis) |
| Async Runtime | Tokio |
| HTTP Client | reqwest |
| Serialization | serde + serde_json |
| Time | chrono |
| Logging | tracing + tracing-subscriber (JSON structured) |
| Error Handling | thiserror |

## Quick Start

### Prerequisites

```bash
# Ubuntu/Debian
sudo apt-get install libopencv-dev libssl-dev pkg-config clang libclang-dev
```

### Build & Run

```bash
cargo build --release

# Run with default config (camera device 0)
./target/release/aadc-watchman

# Run with custom config
WATCHMAN_CONFIG=config.json ./target/release/aadc-watchman

# Adjust log level
RUST_LOG=debug ./target/release/aadc-watchman
```

### Configuration

Create a `config.json` file:

```json
{
  "racks": [
    {
      "id": "RACK-001",
      "location": "DC-Tokyo-A1-Row3",
      "camera": { "Device": 0 },
      "leds": [
        { "label": "PSU-1", "x": 100, "y": 200, "width": 30, "height": 30 },
        { "label": "PSU-2", "x": 100, "y": 250, "width": 30, "height": 30 }
      ]
    }
  ],
  "notification": {
    "sendgrid": {
      "api_key": "SG.xxxx",
      "from_email": "watchman@yukawa.io",
      "to_emails": ["ops@customer.co.jp"]
    },
    "twilio": {
      "account_sid": "ACxxxx",
      "auth_token": "xxxx",
      "from_number": "+81312345678",
      "to_numbers": ["+81901234567"],
      "twiml_base_url": "https://aadc.yukawa.io"
    }
  },
  "surveillance": {
    "frame_interval_ms": 500,
    "capture_dir": "captures",
    "alert_threshold": 3
  }
}
```

### Tests

```bash
cargo test
```

## Design Principles

- **Trait-based extensibility**: Detection and notification logic are abstracted behind traits, enabling future ML-based detectors and WebSocket dashboard integration.
- **Debounced alerting**: Anomalies must persist for `alert_threshold` consecutive frames before firing, preventing false positives from transient flicker.
- **Structured JSON logging**: All events are emitted as structured JSON via `tracing`, ready for ingestion by log aggregation pipelines.
- **Zero-operator architecture**: The system is designed to run autonomously. Human intervention is only required for physical hardware repair.

## License

MIT — YUKAWA LLC
