use thiserror::Error;

pub type Result<T> = std::result::Result<T, CodecError>;

#[derive(Debug, Error)]
pub enum CodecError {
    #[error("invalid {format} data: {message}")]
    InvalidData {
        format: &'static str,
        message: String,
    },
    #[error("unsupported {format} variant: {variant}")]
    Unsupported {
        format: &'static str,
        variant: String,
    },
    #[error("input exceeds the {format} safety limit of {limit} bytes")]
    InputTooLarge { format: &'static str, limit: usize },
    #[error("BLP decode failed: {0}")]
    Blp(String),
    #[error("PNG encode failed: {0}")]
    Png(String),
}

impl CodecError {
    pub(crate) fn invalid(format: &'static str, message: impl Into<String>) -> Self {
        Self::InvalidData {
            format,
            message: message.into(),
        }
    }

    pub(crate) fn unsupported(format: &'static str, variant: impl Into<String>) -> Self {
        Self::Unsupported {
            format,
            variant: variant.into(),
        }
    }
}
