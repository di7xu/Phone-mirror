use std::fmt;
use std::io;

#[derive(Debug)]
pub enum MirrorError {
    Io(io::Error),
    Protocol(String),
    Adb(String),
    InvalidOption(String),
    InvalidUtf8(std::string::FromUtf8Error),
    NotFound(String),
}

impl fmt::Display for MirrorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MirrorError::Io(e) => write!(f, "I/O error: {e}"),
            MirrorError::Protocol(msg) => write!(f, "Protocol error: {msg}"),
            MirrorError::Adb(msg) => write!(f, "ADB error: {msg}"),
            MirrorError::InvalidOption(msg) => write!(f, "Invalid option: {msg}"),
            MirrorError::InvalidUtf8(e) => write!(f, "Invalid UTF-8: {e}"),
            MirrorError::NotFound(msg) => write!(f, "Not found: {msg}"),
        }
    }
}

impl std::error::Error for MirrorError {}

impl From<io::Error> for MirrorError {
    fn from(value: io::Error) -> Self {
        MirrorError::Io(value)
    }
}

impl From<std::string::FromUtf8Error> for MirrorError {
    fn from(value: std::string::FromUtf8Error) -> Self {
        MirrorError::InvalidUtf8(value)
    }
}

pub type Result<T> = std::result::Result<T, MirrorError>;
