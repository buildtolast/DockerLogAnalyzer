use actix_web::{HttpResponse, ResponseError};

#[derive(Debug, thiserror::Error)]
pub enum AlaError {
    #[error("MongoDB error: {0}")]
    Mongo(#[from] mongodb::error::Error),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("BSON error: {0}")]
    Bson(#[from] bson::ser::Error),

    #[error("Parse error: {0}")]
    Parse(String),

    #[error("Config error: {0}")]
    Config(String),

    #[error("API error: {0}")]
    Api(String),

    #[error("Anthropic API error: {0}")]
    Anthropic(String),

    #[error("Docker error: {0}")]
    Docker(String),

    #[error("Not found: {0}")]
    NotFound(String),

    #[error("Feature not available: {0}")]
    NotAvailable(String),
}

impl ResponseError for AlaError {
    fn error_response(&self) -> HttpResponse {
        let status = self.status_code();
        let body = serde_json::json!({
            "error": self.to_string(),
            "status": status.as_u16(),
        });
        HttpResponse::build(status).json(body)
    }

    fn status_code(&self) -> actix_web::http::StatusCode {
        use actix_web::http::StatusCode;
        match self {
            AlaError::NotFound(_) => StatusCode::NOT_FOUND,
            AlaError::NotAvailable(_) => StatusCode::NOT_FOUND,
            AlaError::Config(_) | AlaError::Parse(_) => StatusCode::BAD_REQUEST,
            AlaError::Api(_) => StatusCode::BAD_REQUEST,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}
