use thiserror::Error;

#[derive(Debug, Error)]
pub enum WatchmanError {
    #[error("Detection error: {0}")]
    Detection(String),

    #[error("Notification error: {0}")]
    Notification(String),

    #[error("Configuration error: {0}")]
    Config(String),

    #[error("I/O error: {0}")]
    Io(String),

    #[error("OpenCV error: {0}")]
    OpenCv(#[from] opencv::Error),
}
