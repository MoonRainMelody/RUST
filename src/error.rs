//! 错误处理模块
//!
//! 定义服务中可能出现的各种错误类型

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;
use thiserror::Error;

/// API错误类型
#[derive(Error, Debug)]
pub enum ApiError {
    #[error("Invalid number format: {0}")]
    InvalidFormat(String),

    #[error("Number too large (max {max} digits)")]
    NumberTooLarge { max: usize },

    #[error("Factorization timeout after {0}ms")]
    Timeout(u64),

    #[error("Service unavailable: {0}")]
    ServiceUnavailable(String),

    #[error("Rate limit exceeded")]
    RateLimitExceeded,

    #[error("Invalid request: {0}")]
    BadRequest(String),

    #[error("Internal server error: {0}")]
    InternalError(String),
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, error_message) = match self {
            ApiError::InvalidFormat(msg) => (
                StatusCode::BAD_REQUEST,
                format!("Invalid number format: {}", msg),
            ),
            ApiError::NumberTooLarge { max } => (
                StatusCode::BAD_REQUEST,
                format!("Number too large (max {} digits)", max),
            ),
            ApiError::Timeout(ms) => (
                StatusCode::REQUEST_TIMEOUT,
                format!("Factorization timeout after {}ms", ms),
            ),
            ApiError::ServiceUnavailable(msg) => (
                StatusCode::SERVICE_UNAVAILABLE,
                format!("Service unavailable: {}", msg),
            ),
            ApiError::RateLimitExceeded => (
                StatusCode::TOO_MANY_REQUESTS,
                "Rate limit exceeded".to_string(),
            ),
            ApiError::BadRequest(msg) => (
                StatusCode::BAD_REQUEST,
                format!("Invalid request: {}", msg),
            ),
            ApiError::InternalError(msg) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Internal server error: {}", msg),
            ),
        };

        let body = Json(json!({
            "error": error_message,
            "status": status.as_u16()
        }));

        (status, body).into_response()
    }
}

/// 内部服务错误
#[derive(Error, Debug)]
pub enum ServiceError {
    #[error("Cache error: {0}")]
    CacheError(String),

    #[error("Factorization error: {0}")]
    FactorizationError(String),

    #[error("Configuration error: {0}")]
    ConfigurationError(String),

    #[error("Mining error: {0}")]
    MiningError(String),

    #[error("Scheduler error: {0}")]
    SchedulerError(String),

    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),

    #[error("Parse error: {0}")]
    ParseError(String),

    #[error("Thread error: {0}")]
    ThreadError(String),
}

impl From<ServiceError> for ApiError {
    fn from(err: ServiceError) -> Self {
        match err {
            ServiceError::CacheError(msg) => ApiError::InternalError(format!("Cache error: {}", msg)),
            ServiceError::FactorizationError(msg) => {
                ApiError::InternalError(format!("Factorization error: {}", msg))
            }
            ServiceError::ConfigurationError(msg) => {
                ApiError::InternalError(format!("Configuration error: {}", msg))
            }
            ServiceError::MiningError(msg) => ApiError::InternalError(format!("Mining error: {}", msg)),
            ServiceError::SchedulerError(msg) => {
                ApiError::InternalError(format!("Scheduler error: {}", msg))
            }
            ServiceError::ParseError(msg) => ApiError::BadRequest(format!("Parse error: {}", msg)),
            ServiceError::ThreadError(msg) => {
                ApiError::ServiceUnavailable(format!("Thread error: {}", msg))
            }
            _ => ApiError::InternalError(err.to_string()),
        }
    }
}

/// 服务结果类型
pub type ServiceResult<T> = Result<T, ServiceError>;

/// API结果类型
pub type ApiResult<T> = Result<T, ApiError>;

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::StatusCode;

    #[test]
    fn test_api_error_conversion() {
        let error = ApiError::InvalidFormat("not a number".to_string());
        let response = error.into_response();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[test]
    fn test_service_error_to_api_error() {
        let service_error = ServiceError::ParseError("invalid input".to_string());
        let api_error: ApiError = service_error.into();

        match api_error {
            ApiError::BadRequest(msg) => {
                assert!(msg.contains("Parse error"));
                assert!(msg.contains("invalid input"));
            }
            _ => panic!("Expected BadRequest error"),
        }
    }

    #[test]
    fn test_error_messages() {
        let timeout_error = ApiError::Timeout(5000);
        assert_eq!(timeout_error.to_string(), "Factorization timeout after 5000ms");

        let large_number_error = ApiError::NumberTooLarge { max: 1000 };
        assert_eq!(large_number_error.to_string(), "Number too large (max 1000 digits)");
    }
}