use thiserror::Error;

#[derive(Debug, Error)]
pub enum ZylthraError {
    #[error("schema validation failed: {0}")]
    SchemaValidation(String),

    #[error("cyclic column dependency detected involving: {0}")]
    CyclicDependency(String),

    #[error("expression error: {0}")]
    Expression(String),

    #[error("pattern error: {0}")]
    Pattern(String),

    #[error("network policy blocked request: {0}")]
    NetworkPolicy(String),

    #[error("provider error ({provider}): {message}")]
    Provider { provider: String, message: String },

    #[error("secret persistence violation: {0}")]
    SecretLeak(String),

    #[error("export error: {0}")]
    Export(String),

    #[error("storage error: {0}")]
    Storage(String),

    #[error("generation cancelled by user")]
    Cancelled,

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("yaml error: {0}")]
    Yaml(#[from] serde_yaml::Error),
}

pub type Result<T> = std::result::Result<T, ZylthraError>;
