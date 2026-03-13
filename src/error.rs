use std::error::Error as StdError;
use std::fmt::{Display, Formatter};

pub type AppResult<T> = Result<T, AppError>;

#[derive(Debug)]
pub enum AppError {
    #[cfg(feature = "vision-opencv")]
    OpenCv(opencv::Error),
    Io(std::io::Error),
    Http(reqwest::Error),
    Json(serde_json::Error),
    Config(String),
}

impl Display for AppError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            #[cfg(feature = "vision-opencv")]
            Self::OpenCv(error) => write!(f, "OpenCV error: {error}"),
            Self::Io(error) => write!(f, "I/O error: {error}"),
            Self::Http(error) => write!(f, "HTTP error: {error}"),
            Self::Json(error) => write!(f, "JSON error: {error}"),
            Self::Config(message) => write!(f, "configuration error: {message}"),
        }
    }
}

impl StdError for AppError {}

#[cfg(feature = "vision-opencv")]
impl From<opencv::Error> for AppError {
    fn from(value: opencv::Error) -> Self {
        Self::OpenCv(value)
    }
}

impl From<std::io::Error> for AppError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<reqwest::Error> for AppError {
    fn from(value: reqwest::Error) -> Self {
        Self::Http(value)
    }
}

impl From<serde_json::Error> for AppError {
    fn from(value: serde_json::Error) -> Self {
        Self::Json(value)
    }
}
