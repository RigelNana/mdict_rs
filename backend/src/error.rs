//! Error types for the application

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;
use thiserror::Error;

/// Application error types
#[derive(Error, Debug)]
pub enum AppError {
    #[error("Dictionary not found: {0}")]
    DictNotFound(String),

    #[error("Word not found: {0}")]
    WordNotFound(String),

    #[error("Resource not found: {0}")]
    ResourceNotFound(String),

    #[error("Invalid MDX file: {0}")]
    InvalidMdx(String),

    #[error("Decompression error: {0}")]
    DecompressionError(String),

    #[error("Decryption error: {0}")]
    DecryptionError(String),

    #[error("Database error: {0}")]
    Database(String),

    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),

    #[error("Internal error: {0}")]
    Internal(String),
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, error_message) = match &self {
            AppError::DictNotFound(_) => (StatusCode::NOT_FOUND, self.to_string()),
            AppError::WordNotFound(_) => (StatusCode::NOT_FOUND, self.to_string()),
            AppError::ResourceNotFound(_) => (StatusCode::NOT_FOUND, self.to_string()),
            AppError::InvalidMdx(_) => (StatusCode::BAD_REQUEST, self.to_string()),
            AppError::DecompressionError(_) => (StatusCode::INTERNAL_SERVER_ERROR, self.to_string()),
            AppError::DecryptionError(_) => (StatusCode::INTERNAL_SERVER_ERROR, self.to_string()),
            AppError::Database(_) => (StatusCode::INTERNAL_SERVER_ERROR, "Database error".to_string()),
            AppError::IoError(_) => (StatusCode::INTERNAL_SERVER_ERROR, "IO error".to_string()),
            AppError::Internal(_) => (StatusCode::INTERNAL_SERVER_ERROR, self.to_string()),
        };

        let body = Json(json!({
            "error": error_message,
        }));

        (status, body).into_response()
    }
}

pub type Result<T> = std::result::Result<T, AppError>;
