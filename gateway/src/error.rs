use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use thiserror::Error;

/// Error surfaced to clients, following RFC 7807 problem details.
#[derive(Debug, Error)]
pub enum ApiError {
    #[error("authentication required")]
    Unauthorized,

    #[error("forbidden: {0}")]
    Forbidden(String),

    #[error("object or bucket not found: {0}")]
    NotFound(String),

    #[error("invalid parameters: {0}")]
    BadRequest(String),

    #[error("payload too large; max is {0} bytes")]
    PayloadTooLarge(u64),

    #[error("too many requests; retry after {0} seconds")]
    TooManyRequests(u64),

    #[error("internal server error: {0}")]
    Internal(String),
}

impl ApiError {
    pub fn status_code(&self) -> u16 {
        match self {
            Self::Unauthorized => 401,
            Self::Forbidden(_) => 403,
            Self::NotFound(_) => 404,
            Self::BadRequest(_) => 400,
            Self::PayloadTooLarge(_) => 413,
            Self::TooManyRequests(_) => 429,
            Self::Internal(_) => 500,
        }
    }

    pub fn type_url(&self) -> &'static str {
        match self {
            Self::Unauthorized => "/errors/unauthorized",
            Self::Forbidden(_) => "/errors/forbidden",
            Self::NotFound(_) => "/errors/not-found",
            Self::BadRequest(_) => "/errors/bad-request",
            Self::PayloadTooLarge(_) => "/errors/payload-too-large",
            Self::TooManyRequests(_) => "/errors/too-many-requests",
            Self::Internal(_) => "/errors/internal",
        }
    }
}

impl From<crate::s3::S3Error> for ApiError {
    fn from(e: crate::s3::S3Error) -> Self {
        match e {
            crate::s3::S3Error::NotFound => ApiError::NotFound("resource not found".into()),
            crate::s3::S3Error::Other(msg) => ApiError::Internal(msg),
        }
    }
}

/// RFC 7807 problem detail document.
#[derive(Debug, Serialize)]
pub struct Problem {
    pub r#type: String,
    pub title: String,
    pub status: u16,
    pub detail: String,
    pub instance: String,
}

impl Problem {
    pub fn from_error(err: &ApiError, instance: &str) -> Self {
        Self {
            r#type: err.type_url().to_string(),
            title: match err {
                ApiError::BadRequest(_) => "Bad Request",
                ApiError::Unauthorized => "Unauthorized",
                ApiError::Forbidden(_) => "Forbidden",
                ApiError::NotFound(_) => "Not Found",
                ApiError::PayloadTooLarge(_) => "Payload Too Large",
                ApiError::TooManyRequests(_) => "Too Many Requests",
                ApiError::Internal(_) => "Internal Server Error",
            }
            .to_string(),
            status: err.status_code(),
            detail: err.to_string(),
            instance: instance.to_string(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status =
            StatusCode::from_u16(self.status_code()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let retry_after = match self {
            ApiError::TooManyRequests(secs) => Some(secs),
            _ => None,
        };
        let body = Problem::from_error(&self, "unknown");
        let payload = serde_json::to_vec(&body).unwrap_or_else(|_| b"{}".to_vec());
        let mut response = (
            status,
            [(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/problem+json"),
            )],
            payload,
        )
            .into_response();
        if let Some(secs) = retry_after {
            if let Ok(val) = HeaderValue::from_str(&secs.to_string()) {
                response.headers_mut().insert(header::RETRY_AFTER, val);
            }
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_codes() {
        assert_eq!(ApiError::Unauthorized.status_code(), 401);
        assert_eq!(ApiError::Forbidden("x".into()).status_code(), 403);
        assert_eq!(ApiError::NotFound("x".into()).status_code(), 404);
        assert_eq!(ApiError::BadRequest("x".into()).status_code(), 400);
        assert_eq!(ApiError::PayloadTooLarge(1).status_code(), 413);
        assert_eq!(ApiError::TooManyRequests(1).status_code(), 429);
        assert_eq!(ApiError::Internal("x".into()).status_code(), 500);
    }

    #[test]
    fn problem_shape() {
        let p = Problem::from_error(&ApiError::NotFound("key".into()), "/v1/buckets/b");
        assert_eq!(p.status, 404);
        assert_eq!(p.title, "Not Found");
        assert!(p.detail.contains("key"));
        assert_eq!(p.r#type, "/errors/not-found");
    }
}
