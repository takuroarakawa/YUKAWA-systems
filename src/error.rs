use thiserror::Error;

pub type Result<T> = std::result::Result<T, WatchmanError>;

#[derive(Debug, Error)]
pub enum WatchmanError {
    #[error("configuration error: {0}")]
    Config(String),
    #[error("opencv error: {0}")]
    OpenCv(#[from] opencv::Error),
    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization error: {0}")]
    SerdeJson(#[from] serde_json::Error),
    #[error("notification error: {0}")]
    Notification(String),
}
