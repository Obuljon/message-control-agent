use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum DomainError {
    #[error("invalid {kind}: {reason}")]
    InvalidValue { kind: &'static str, reason: &'static str },

    #[error("invalid state transition for {entity}: {from} -> {to}")]
    InvalidTransition { entity: &'static str, from: &'static str, to: &'static str },

    #[error("permission denied: {reason}")]
    PermissionDenied { reason: &'static str },

    #[error("unknown action: {0}")]
    UnknownAction(String),
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum PortError {
    #[error(transparent)]
    Domain(#[from] DomainError),

    #[error("record not found")]
    NotFound,

    #[error("record conflicts with an existing record")]
    Conflict,

    #[error("operation is temporarily unavailable")]
    Transient,

    #[error("internal storage operation failed")]
    Internal,
}

pub type DomainResult<T> = Result<T, DomainError>;
pub type PortResult<T> = Result<T, PortError>;
